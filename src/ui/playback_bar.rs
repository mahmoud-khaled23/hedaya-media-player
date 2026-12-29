use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::prelude::*;

use crate::models::{PlaybackState, RepeatMode, Track};
use crate::ui::widgets::{self, Cover};
use crate::utils::time::{format_duration_ms, format_ms};

#[derive(Clone)]
pub struct PlaybackBar {
    pub widget: gtk::Box,
    pub cover: Cover,
    pub title: gtk::Label,
    pub artist: gtk::Label,
    pub track_button: gtk::Button,
    pub favorite: gtk::Button,
    pub prev: gtk::Button,
    pub rewind: gtk::Button,
    pub play: gtk::Button,
    pub forward: gtk::Button,
    pub next: gtk::Button,
    pub seek: gtk::Scale,
    pub position: gtk::Label,
    pub duration: gtk::Label,
    pub volume: gtk::Scale,
    pub shuffle: gtk::ToggleButton,
    pub repeat: gtk::Button,
    left_box: gtk::Box,
    right_box: gtk::Box,
    volume_box: gtk::Box,
    meta: gtk::Box,
    shown: Rc<RefCell<String>>,
    active: Rc<Cell<bool>>,
    duration_ms: Rc<Cell<u64>>,
}

impl PlaybackBar {
    pub fn new() -> Self {
        let cover = Cover::new(48, "audio-x-generic-symbolic", "hedaya-idle");
        cover.widget.add_css_class("hd-bar-cover");

        let title = gtk::Label::new(Some("Nothing playing"));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_max_width_chars(18);
        title.set_width_chars(1);
        title.add_css_class("hd-bar-title");
        let artist = gtk::Label::new(Some(""));
        artist.set_xalign(0.0);
        artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        artist.set_max_width_chars(20);
        artist.set_width_chars(1);
        artist.add_css_class("hd-bar-artist");

        let meta = gtk::Box::new(gtk::Orientation::Vertical, 1);
        meta.set_valign(gtk::Align::Center);
        meta.set_hexpand(true);
        meta.set_size_request(96, -1);
        meta.append(&title);
        meta.append(&artist);

        let track_content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        track_content.append(&cover.widget);
        track_content.append(&meta);

        let track_button = gtk::Button::new();
        track_button.add_css_class("hd-track-button");
        track_button.set_child(Some(&track_content));
        track_button.set_hexpand(true);
        track_button.set_tooltip_text(Some("Open Now Playing"));
        widgets::set_accessible(
            &track_button,
            "Now playing: nothing",
            Some("Open the full Now Playing screen"),
        );

        let favorite = widgets::icon_button("non-starred-symbolic", "Add to favorites");
        favorite.add_css_class("hd-bar-fav");
        favorite.set_sensitive(false);
        favorite.set_widget_name("bar-favorite");

        let left_box = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        left_box.set_size_request(268, -1);
        left_box.set_hexpand(false);
        left_box.set_valign(gtk::Align::Center);
        left_box.append(&track_button);
        left_box.append(&favorite);

        let prev = widgets::icon_button("media-skip-backward-symbolic", "Previous (Left)");
        let rewind = widgets::icon_button(
            "media-seek-backward-symbolic",
            "Rewind 10 seconds (Alt+Left)",
        );
        rewind.set_widget_name("bar-rewind");
        let play = widgets::icon_button("media-playback-start-symbolic", "Play (Space)");
        play.add_css_class("hd-bar-play");
        play.set_widget_name("bar-play");
        let forward = widgets::icon_button(
            "media-seek-forward-symbolic",
            "Forward 10 seconds (Alt+Right)",
        );
        forward.set_widget_name("bar-forward");
        let next = widgets::icon_button("media-skip-forward-symbolic", "Next (Right)");
        let transport = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        transport.set_halign(gtk::Align::Center);
        transport.append(&prev);
        transport.append(&rewind);
        transport.append(&play);
        transport.append(&forward);
        transport.append(&next);

        let position = gtk::Label::new(Some("0:00"));
        position.add_css_class("hd-bar-time");
        position.set_width_chars(4);
        position.set_xalign(1.0);
        widgets::apply_numerals(&position);

        let duration = gtk::Label::new(Some("0:00"));
        duration.add_css_class("hd-bar-time");
        duration.set_width_chars(4);
        duration.set_xalign(0.0);
        widgets::apply_numerals(&duration);

        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        seek.add_css_class("hd-scale");
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        seek.set_sensitive(false);
        seek.set_tooltip_text(Some("Seek"));
        widgets::set_accessible(&seek, "Seek playback position", None);

        let timeline = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        timeline.set_hexpand(true);
        timeline.set_valign(gtk::Align::Center);
        timeline.append(&position);
        timeline.append(&seek);
        timeline.append(&duration);

        let center = gtk::Box::new(gtk::Orientation::Vertical, 4);
        center.add_css_class("hd-bar-center");
        center.set_hexpand(true);
        center.set_valign(gtk::Align::Center);
        center.append(&transport);
        center.append(&timeline);

        let shuffle = gtk::ToggleButton::new();
        shuffle.set_icon_name("media-playlist-shuffle-symbolic");
        shuffle.add_css_class("hd-icon-button");
        shuffle.set_tooltip_text(Some("Shuffle"));
        widgets::set_accessible(&shuffle, "Shuffle", None);

        let repeat = widgets::icon_button("media-playlist-repeat-symbolic", "Repeat off");
        repeat.set_widget_name("bar-repeat");

        let volume_icon = gtk::Image::from_icon_name("audio-volume-high-symbolic");
        volume_icon.add_css_class("hd-muted");
        volume_icon.set_pixel_size(18);

        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
        volume.add_css_class("hd-scale");
        volume.set_value(1.0);
        volume.set_draw_value(false);
        volume.set_size_request(96, -1);
        volume.set_hexpand(false);
        volume.set_valign(gtk::Align::Center);
        volume.set_tooltip_text(Some("Volume (Ctrl+Up / Ctrl+Down)"));
        widgets::set_accessible(&volume, "Volume", None);

        let volume_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        volume_box.set_valign(gtk::Align::Center);
        volume_box.append(&volume_icon);
        volume_box.append(&volume);

        let right_box = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        right_box.add_css_class("hd-bar-right");
        right_box.set_size_request(268, -1);
        right_box.set_hexpand(false);
        right_box.set_halign(gtk::Align::End);
        right_box.set_valign(gtk::Align::Center);
        let right_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        right_spacer.set_hexpand(true);
        right_box.append(&right_spacer);
        right_box.append(&shuffle);
        right_box.append(&repeat);
        right_box.append(&volume_box);

        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        widget.add_css_class("hd-playbar");
        widget.set_hexpand(true);
        widget.set_valign(gtk::Align::End);
        widget.set_height_request(72);
        widget.append(&left_box);
        widget.append(&center);
        widget.append(&right_box);

        Self {
            widget,
            cover,
            title,
            artist,
            track_button,
            favorite,
            prev,
            rewind,
            play,
            forward,
            next,
            seek,
            position,
            duration,
            volume,
            shuffle,
            repeat,
            left_box,
            right_box,
            volume_box,
            meta,
            shown: Rc::new(RefCell::new(String::new())),
            active: Rc::new(Cell::new(false)),
            duration_ms: Rc::new(Cell::new(0)),
        }
    }

    pub fn set_track(&self, track: Option<&Track>) {
        let signature = widgets::track_signature(track);
        if *self.shown.borrow() == signature {
            return;
        }
        *self.shown.borrow_mut() = signature;
        match track {
            Some(track) => {
                self.title.set_text(track.display_title());
                self.artist.set_text(track.display_artist());
                let seed = widgets::track_seed(track);
                self.cover.set_seed(&seed);
                self.cover.set_artwork(track.artwork_path.as_deref());
                self.favorite.set_sensitive(true);
                self.set_favorite(track.favorite);
                let accessible = format!(
                    "Now playing: {} — {}. Open full player.",
                    track.display_title(),
                    track.display_artist()
                );
                widgets::set_accessible(&self.track_button, &accessible, None);
            }
            None => {
                self.title.set_text("Nothing playing");
                self.artist.set_text("");
                self.cover.set_seed("hedaya-idle");
                self.cover.set_artwork(None);
                self.favorite.set_sensitive(false);
                self.set_favorite(false);
                widgets::set_accessible(
                    &self.track_button,
                    "Nothing playing",
                    Some("Open the full Now Playing screen"),
                );
            }
        }
    }

    pub fn set_favorite(&self, favorite: bool) {
        if favorite {
            self.favorite.set_icon_name("starred-symbolic");
            self.favorite.add_css_class("hd-fav-active");
            self.favorite
                .set_tooltip_text(Some("Remove from favorites"));
            widgets::set_accessible(&self.favorite, "Remove from favorites", None);
        } else {
            self.favorite.set_icon_name("non-starred-symbolic");
            self.favorite.remove_css_class("hd-fav-active");
            self.favorite.set_tooltip_text(Some("Add to favorites"));
            widgets::set_accessible(&self.favorite, "Add to favorites", None);
        }
    }

    pub fn set_state(&self, state: PlaybackState) {
        self.active.set(state.is_active());
        self.update_seek_sensitivity();
        let playing = matches!(state, PlaybackState::Playing | PlaybackState::Loading);
        self.play.set_icon_name(if playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        });
        let tooltip = if playing {
            "Pause (Space)"
        } else {
            "Play (Space)"
        };
        self.play.set_tooltip_text(Some(tooltip));
        widgets::set_accessible(&self.play, tooltip, None);
    }

    pub fn set_progress(&self, position_ms: u64, duration_ms: u64, seeking: bool) {
        self.duration_ms.set(duration_ms);
        self.update_seek_sensitivity();
        self.position.set_text(&format_ms(position_ms));
        self.duration
            .set_text(&format_duration_ms(Some(duration_ms)));
        if !seeking {
            let max = duration_ms.max(1) as f64;
            self.seek.set_range(0.0, max);
            self.seek.set_value(position_ms.min(duration_ms) as f64);
        }
    }

    fn update_seek_sensitivity(&self) {
        let can_seek = self.active.get() && self.duration_ms.get() > 0;
        self.seek.set_sensitive(can_seek);
        self.rewind.set_sensitive(can_seek);
        self.forward.set_sensitive(can_seek);
    }

    pub fn set_repeat(&self, mode: RepeatMode) {
        self.repeat.set_tooltip_text(Some(mode.tooltip()));
        widgets::set_accessible(&self.repeat, mode.tooltip(), None);
        match mode {
            RepeatMode::Off => {
                self.repeat.remove_css_class("hd-active");
                self.repeat.set_icon_name("media-playlist-repeat-symbolic");
            }
            RepeatMode::All => {
                self.repeat.add_css_class("hd-active");
                self.repeat.set_icon_name("media-playlist-repeat-symbolic");
            }
            RepeatMode::One => {
                self.repeat.add_css_class("hd-active");
                self.repeat
                    .set_icon_name("media-playlist-repeat-song-symbolic");
            }
        }
    }

    pub fn set_volume(&self, volume: f64) {
        if (self.volume.value() - volume).abs() > 0.001 {
            self.volume.set_value(volume);
        }
    }

    pub fn set_shuffle(&self, enabled: bool) {
        if self.shuffle.is_active() != enabled {
            self.shuffle.set_active(enabled);
        }
    }

    /// Adapts the 72px transport bar for narrow windows.
    pub fn set_narrow(&self, narrow: bool) {
        self.artist.set_visible(!narrow);
        self.volume_box.set_visible(!narrow);
        if narrow {
            self.left_box.set_size_request(190, -1);
            self.right_box.set_size_request(-1, -1);
            self.meta.set_size_request(64, -1);
            self.title.set_max_width_chars(8);
            self.artist.set_max_width_chars(8);
        } else {
            self.left_box.set_size_request(268, -1);
            self.right_box.set_size_request(268, -1);
            self.meta.set_size_request(96, -1);
            self.title.set_max_width_chars(18);
            self.artist.set_max_width_chars(20);
        }
    }
}

impl Default for PlaybackBar {
    fn default() -> Self {
        Self::new()
    }
}
