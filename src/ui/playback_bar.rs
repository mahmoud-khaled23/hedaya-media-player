use gtk::prelude::*;

use crate::models::{PlaybackState, RepeatMode, Track};
use crate::utils::time::{format_duration_ms, format_ms};

#[derive(Clone)]
pub struct PlaybackBar {
    pub widget: gtk::Box,
    pub artwork: gtk::Image,
    pub title: gtk::Label,
    pub artist: gtk::Label,
    pub prev: gtk::Button,
    pub play: gtk::Button,
    pub next: gtk::Button,
    pub seek: gtk::Scale,
    pub position: gtk::Label,
    pub duration: gtk::Label,
    pub volume: gtk::Scale,
    pub shuffle: gtk::ToggleButton,
    pub repeat: gtk::Button,
}

impl PlaybackBar {
    pub fn new() -> Self {
        let artwork = gtk::Image::from_icon_name("audio-x-generic-symbolic");
        artwork.set_pixel_size(48);
        artwork.set_tooltip_text(Some("Album artwork"));

        let title = gtk::Label::new(Some("Nothing playing"));
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.add_css_class("heading");
        let artist = gtk::Label::new(Some(""));
        artist.set_xalign(0.0);
        artist.add_css_class("dim-label");
        artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let meta = gtk::Box::new(gtk::Orientation::Vertical, 2);
        meta.set_hexpand(true);
        meta.set_size_request(160, -1);
        meta.append(&title);
        meta.append(&artist);

        let prev = gtk::Button::from_icon_name("media-skip-backward-symbolic");
        prev.set_tooltip_text(Some("Previous (Left)"));
        let play = gtk::Button::from_icon_name("media-playback-start-symbolic");
        play.set_tooltip_text(Some("Play (Space)"));
        play.add_css_class("suggested-action");
        let next = gtk::Button::from_icon_name("media-skip-forward-symbolic");
        next.set_tooltip_text(Some("Next (Right)"));
        let transport = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        transport.append(&prev);
        transport.append(&play);
        transport.append(&next);

        let position = gtk::Label::new(Some("0:00"));
        let duration = gtk::Label::new(Some("0:00"));
        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        seek.set_sensitive(false);
        seek.set_tooltip_text(Some("Seek"));
        let timeline = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        timeline.set_hexpand(true);
        timeline.append(&position);
        timeline.append(&seek);
        timeline.append(&duration);

        let shuffle = gtk::ToggleButton::new();
        shuffle.set_icon_name("media-playlist-shuffle-symbolic");
        shuffle.set_tooltip_text(Some("Shuffle"));
        let repeat = gtk::Button::from_icon_name("media-playlist-repeat-symbolic");
        repeat.set_tooltip_text(Some("Repeat off"));

        let volume_icon = gtk::Image::from_icon_name("audio-volume-high-symbolic");
        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
        volume.set_value(1.0);
        volume.set_draw_value(false);
        volume.set_size_request(100, -1);
        volume.set_tooltip_text(Some("Volume (Ctrl+Up / Ctrl+Down)"));

        let extras = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        extras.append(&shuffle);
        extras.append(&repeat);
        extras.append(&volume_icon);
        extras.append(&volume);

        let widget = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        widget.add_css_class("toolbar");
        widget.set_margin_top(8);
        widget.set_margin_bottom(8);
        widget.set_margin_start(12);
        widget.set_margin_end(12);
        widget.append(&artwork);
        widget.append(&meta);
        widget.append(&transport);
        widget.append(&timeline);
        widget.append(&extras);

        Self {
            widget,
            artwork,
            title,
            artist,
            prev,
            play,
            next,
            seek,
            position,
            duration,
            volume,
            shuffle,
            repeat,
        }
    }

    pub fn set_track(&self, track: Option<&Track>) {
        match track {
            Some(track) => {
                self.title.set_text(track.display_title());
                self.artist.set_text(track.display_artist());
                if let Some(path) = &track.artwork_path {
                    if std::path::Path::new(path).exists() {
                        self.artwork.set_from_file(Some(path));
                        return;
                    }
                }
                self.artwork.set_icon_name(Some("audio-x-generic-symbolic"));
            }
            None => {
                self.title.set_text("Nothing playing");
                self.artist.set_text("");
                self.artwork.set_icon_name(Some("audio-x-generic-symbolic"));
            }
        }
    }

    pub fn set_state(&self, state: PlaybackState) {
        self.seek.set_sensitive(state.is_active());
        let playing = matches!(state, PlaybackState::Playing | PlaybackState::Loading);
        self.play.set_icon_name(if playing {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        });
        self.play.set_tooltip_text(Some(if playing {
            "Pause (Space)"
        } else {
            "Play (Space)"
        }));
    }

    pub fn set_progress(&self, position_ms: u64, duration_ms: u64, seeking: bool) {
        self.position.set_text(&format_ms(position_ms));
        self.duration
            .set_text(&format_duration_ms(Some(duration_ms)));
        if !seeking {
            let max = duration_ms.max(1) as f64;
            self.seek.set_range(0.0, max);
            self.seek.set_value(position_ms.min(duration_ms) as f64);
        }
    }

    pub fn set_repeat(&self, mode: RepeatMode) {
        self.repeat.set_tooltip_text(Some(mode.tooltip()));
        match mode {
            RepeatMode::Off => {
                self.repeat.remove_css_class("accent");
                self.repeat.set_icon_name("media-playlist-repeat-symbolic");
            }
            RepeatMode::All => {
                self.repeat.add_css_class("accent");
                self.repeat.set_icon_name("media-playlist-repeat-symbolic");
            }
            RepeatMode::One => {
                self.repeat.add_css_class("accent");
                self.repeat
                    .set_icon_name("media-playlist-repeat-song-symbolic");
            }
        }
    }
}

impl Default for PlaybackBar {
    fn default() -> Self {
        Self::new()
    }
}
