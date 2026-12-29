//! Small shared GTK building blocks for the Concept D interface.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use gtk::glib;
use gtk::pango;
use gtk::prelude::*;
use libadwaita as adw;

use crate::library::artwork;
use crate::ui::palette;

/// Sets the accessible label and optional description for a widget.
pub fn set_accessible(widget: &impl IsA<gtk::Accessible>, label: &str, description: Option<&str>) {
    let mut properties = vec![gtk::accessible::Property::Label(label)];
    if let Some(description) = description {
        properties.push(gtk::accessible::Property::Description(description));
    }
    widget.update_property(&properties);
}

/// Applies tabular numerals so timecodes and counters do not jitter.
pub fn apply_numerals(label: &gtk::Label) {
    let attrs = pango::AttrList::new();
    attrs.insert(pango::AttrFontFeatures::new("tnum"));
    label.set_attributes(Some(&attrs));
}

/// Replaces any previous palette class with the deterministic class for `seed`.
pub fn apply_palette_class(widget: &impl IsA<gtk::Widget>, seed: &str) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    for index in 0..palette::PALETTE_COUNT {
        widget.remove_css_class(&format!("hd-pal-{index}"));
    }
    widget.add_css_class(&palette::palette_css_class(seed));
}

/// A small colored dot that identifies an item's deterministic palette.
pub fn palette_dot(seed: &str) -> gtk::Box {
    let dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot.add_css_class("hd-dot");
    dot.set_size_request(9, 9);
    dot.set_valign(gtk::Align::Center);
    dot.set_halign(gtk::Align::Center);
    dot.set_can_target(false);
    apply_palette_class(&dot, seed);
    dot
}

pub fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::from_icon_name(icon);
    button.add_css_class("hd-icon-button");
    button.set_tooltip_text(Some(tooltip));
    set_accessible(&button, tooltip, None);
    button
}

pub fn label_button(label: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.add_css_class("hd-button");
    button.set_tooltip_text(Some(tooltip));
    set_accessible(&button, tooltip, None);
    button
}

pub fn primary_button(label: &str, tooltip: &str) -> gtk::Button {
    let button = label_button(label, tooltip);
    button.add_css_class("suggested-action");
    button.add_css_class("hd-primary");
    button
}

/// A two-line section heading used at the top of content pages.
pub fn page_heading(title: &str, subtitle: &str) -> gtk::Box {
    let heading = gtk::Label::new(Some(title));
    heading.set_xalign(0.0);
    heading.add_css_class("hd-page-title");
    heading.set_wrap(true);

    let sub = gtk::Label::new(Some(subtitle));
    sub.set_xalign(0.0);
    sub.add_css_class("hd-body");
    sub.add_css_class("dim-label");
    sub.set_wrap(true);
    sub.set_visible(!subtitle.is_empty());

    let container = gtk::Box::new(gtk::Orientation::Vertical, 2);
    container.set_widget_name("page-heading");
    container.add_css_class("hd-page-heading");
    container.append(&heading);
    container.append(&sub);
    container
}

/// A pill-shaped tab / filter button.
pub fn pill_tab(label: &str, tooltip: &str) -> gtk::ToggleButton {
    let button = gtk::ToggleButton::with_label(label);
    button.add_css_class("hd-pill-tab");
    button.set_tooltip_text(Some(tooltip));
    set_accessible(&button, label, Some(tooltip));
    button
}

#[derive(Clone)]
pub struct Cover {
    pub widget: gtk::Overlay,
    pub picture: gtk::Picture,
    pub fallback: gtk::Box,
    pub icon: gtk::Image,
    pub size: i32,
    shown_artwork: Rc<RefCell<Option<Option<String>>>>,
}

impl Cover {
    pub fn new(size: i32, fallback_icon: &str, seed: &str) -> Self {
        let size = size.max(24);
        let picture = gtk::Picture::new();
        picture.set_size_request(size, size);
        picture.set_content_fit(gtk::ContentFit::Cover);
        picture.set_can_shrink(true);
        picture.set_hexpand(true);
        picture.set_vexpand(true);
        picture.set_halign(gtk::Align::Fill);
        picture.set_valign(gtk::Align::Fill);
        picture.set_overflow(gtk::Overflow::Hidden);
        picture.add_css_class("hd-cover-picture");
        picture.set_widget_name("art");
        picture.set_visible(false);

        let icon = gtk::Image::from_icon_name(fallback_icon);
        icon.set_pixel_size((size / 3).clamp(18, 64));
        icon.add_css_class("hd-cover-icon");
        icon.set_widget_name("art-fallback");
        icon.set_halign(gtk::Align::Center);
        icon.set_valign(gtk::Align::Center);

        let fallback = gtk::Box::new(gtk::Orientation::Vertical, 0);
        fallback.set_size_request(size, size);
        fallback.set_halign(gtk::Align::Fill);
        fallback.set_valign(gtk::Align::Fill);
        fallback.set_hexpand(true);
        fallback.set_vexpand(true);
        fallback.set_overflow(gtk::Overflow::Hidden);
        fallback.add_css_class("hd-cover-fallback");
        fallback.add_css_class("hd-gradient");
        fallback.set_widget_name("art-fallback-box");
        fallback.append(&icon);
        apply_palette_class(&fallback, seed);

        let widget = gtk::Overlay::new();
        widget.set_size_request(size, size);
        widget.set_halign(gtk::Align::Center);
        widget.set_valign(gtk::Align::Center);
        widget.set_overflow(gtk::Overflow::Hidden);
        widget.add_css_class("hd-cover");
        widget.set_widget_name("art-box");
        widget.set_child(Some(&fallback));
        widget.add_overlay(&picture);

        Self {
            widget,
            picture,
            fallback,
            icon,
            size,
            shown_artwork: Rc::new(RefCell::new(None)),
        }
    }

    pub fn set_seed(&self, seed: &str) {
        apply_palette_class(&self.fallback, seed);
    }

    /// Resizes the cover when the layout switches to a narrow presentation.
    pub fn resize(&self, size: i32) {
        let size = size.max(24);
        self.widget.set_size_request(size, size);
        self.picture.set_size_request(size, size);
        self.fallback.set_size_request(size, size);
        self.icon.set_pixel_size((size / 3).clamp(18, 64));
    }

    pub fn set_artwork(&self, path: Option<&str>) {
        let key = path.map(str::to_string);
        if self.shown_artwork.borrow().as_ref() == Some(&key) {
            return;
        }
        *self.shown_artwork.borrow_mut() = Some(key);
        let thumb_size = ((self.size as f64) * 1.6).round() as u32;
        let loaded = load_artwork_path(path, thumb_size);
        if let Some(loaded) = loaded {
            self.picture.set_filename(Some(loaded));
            self.picture.set_visible(true);
            self.fallback.set_visible(false);
        } else {
            self.picture.set_filename(None::<&str>);
            self.picture.set_visible(false);
            self.fallback.set_visible(true);
        }
    }
}

fn load_artwork_path(path: Option<&str>, thumb_size: u32) -> Option<std::path::PathBuf> {
    let path = path?;
    let path = Path::new(path);
    if !path.exists() {
        return None;
    }
    artwork::display_artwork(path, thumb_size)
}

/// Updates named `art` / `art-fallback` children created by [`Cover`].
pub fn set_cover_artwork(
    root: &impl IsA<gtk::Widget>,
    path: Option<&str>,
    seed: Option<&str>,
    thumb_size: u32,
) {
    if let Some(seed) = seed {
        if let Some(fallback_box) = find_named::<gtk::Box>(root, "art-fallback-box") {
            apply_palette_class(&fallback_box, seed);
        }
    }
    let picture = find_named::<gtk::Picture>(root, "art");
    let fallback_icon = find_named::<gtk::Image>(root, "art-fallback");
    let fallback_box = find_named::<gtk::Box>(root, "art-fallback-box");
    let loaded = load_artwork_path(path, thumb_size);
    if let (Some(picture), Some(loaded)) = (picture.as_ref(), loaded) {
        picture.set_filename(Some(loaded));
        picture.set_visible(true);
        if let Some(icon) = fallback_icon {
            icon.set_visible(false);
        }
        if let Some(fallback_box) = fallback_box {
            fallback_box.set_visible(false);
        }
    } else {
        if let Some(picture) = picture {
            picture.set_filename(None::<&str>);
            picture.set_visible(false);
        }
        if let Some(icon) = fallback_icon {
            icon.set_visible(true);
        }
        if let Some(fallback_box) = fallback_box {
            fallback_box.set_visible(true);
        }
    }
}

/// Recursively finds a descendant (or the root) by widget name.
pub fn find_named<T>(root: &impl IsA<gtk::Widget>, name: &str) -> Option<T>
where
    T: IsA<gtk::Widget> + glib::types::StaticType,
{
    let widget = root.upcast_ref::<gtk::Widget>();
    if widget.widget_name() == name {
        if let Ok(found) = widget.clone().downcast::<T>() {
            return Some(found);
        }
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_named::<T>(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}

/// Walks all descendants and collects widgets matching a CSS class.
pub fn has_descendant_with_name(root: &impl IsA<gtk::Widget>, name: &str) -> bool {
    find_named::<gtk::Widget>(root, name).is_some()
}

/// Formats a compact accessible description for album/artist cards.
pub fn card_accessible_label(title: &str, detail: &str) -> String {
    if detail.trim().is_empty() {
        title.to_string()
    } else {
        format!("{title} — {detail}")
    }
}

/// Shared deterministic seeds so a cover, card banner, and stage all agree.
pub fn album_seed(album: &str, artist: &str) -> String {
    format!("album|{}|{}", album.trim(), artist.trim())
}

pub fn track_seed(track: &crate::models::Track) -> String {
    album_seed(track.display_album(), track.display_artist())
}

/// Stable identity for the currently displayed track so frequent progress
/// updates never reload artwork or rebuild labels for an unchanged track.
pub fn track_signature(track: Option<&crate::models::Track>) -> String {
    match track {
        Some(track) => format!(
            "track|{}|{}|{}|{}|{}|{}|{}",
            track.id,
            track.path,
            track.title,
            track.artist,
            track.album,
            track.album_artist,
            track.artwork_path.as_deref().unwrap_or("")
        ),
        None => "none".to_string(),
    }
}

pub fn artist_seed(name: &str) -> String {
    format!("artist|{}", name.trim())
}

pub fn playlist_seed(name: &str) -> String {
    format!("playlist|{}", name.trim())
}

/// Wraps an empty state so it picks up the shared atmospheric styling.
pub fn style_status_page(page: &adw::StatusPage) {
    page.add_css_class("hd-empty");
}
