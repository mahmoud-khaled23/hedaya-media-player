use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::{PlaybackState, RepeatMode, Track};
use crate::ui::library_view::{empty_page, fill_store, track_list_view};
use crate::ui::playback_highlight::PlaybackHighlight;
use crate::ui::widgets::{self, Cover};
use crate::utils::time::{format_duration_ms, format_ms};

#[derive(Clone)]
pub struct QueueView {
    pub widget: gtk::Box,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub clear: gtk::Button,
    pub remove: gtk::Button,
    pub up: gtk::Button,
    pub down: gtk::Button,
    pub shuffle: gtk::Button,
    pub empty: adw::StatusPage,
    pub stack: gtk::Stack,
    pub status: gtk::Label,
    pub now_playing_button: gtk::Button,
}

impl QueueView {
    pub fn new(highlight: &PlaybackHighlight) -> Self {
        let now_playing_button = gtk::Button::with_label("Now Playing");
        now_playing_button.add_css_class("hd-button");
        now_playing_button.set_tooltip_text(Some("Open the full Now Playing screen"));
        now_playing_button.set_widget_name("queue-now-playing");

        let clear = widgets::label_button("Clear Queue", "Remove every track from the queue");
        let remove = widgets::label_button("Remove", "Remove the selected queue entries");
        let up = widgets::label_button("Move Up", "Move the selected tracks up");
        let down = widgets::label_button("Move Down", "Move the selected tracks down");
        let shuffle = widgets::label_button("Shuffle Queue", "Toggle shuffle");

        let actions = gtk::FlowBox::new();
        actions.add_css_class("hd-action-flow");
        actions.set_selection_mode(gtk::SelectionMode::None);
        actions.set_max_children_per_line(5);
        actions.set_min_children_per_line(1);
        actions.set_column_spacing(8);
        actions.set_row_spacing(6);
        actions.set_halign(gtk::Align::Start);
        actions.append(&shuffle);
        actions.append(&up);
        actions.append(&down);
        actions.append(&remove);
        actions.append(&clear);

        let status = gtk::Label::new(Some("Queue is empty"));
        status.set_xalign(0.0);
        status.add_css_class("hd-status");
        status.add_css_class("hd-caption");
        widgets::apply_numerals(&status);

        let (list, store) = track_list_view(highlight);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shell.add_css_class("hd-list-shell");
        shell.set_vexpand(true);
        shell.append(&scrolled);
        let empty = empty_page(
            "media-playlist-consecutive-symbolic",
            "Queue is empty",
            "Play a track, or add tracks from the library. You can also drag tracks into the queue.",
        );
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&shell, Some("list"));
        stack.add_named(&empty, Some("empty"));

        let heading = widgets::page_heading("Queue", "What is playing now and what comes next.");
        let heading_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        heading_row.append(&heading);
        heading_row.append(&now_playing_button);

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("hd-page");
        widget.set_vexpand(true);
        widget.append(&heading_row);
        widget.append(&actions);
        widget.append(&status);
        widget.append(&stack);

        Self {
            widget,
            list,
            store,
            clear,
            remove,
            up,
            down,
            shuffle,
            empty,
            stack,
            status,
            now_playing_button,
        }
    }

    pub fn set_tracks(&self, tracks: &[Track]) {
        fill_store(&self.store, tracks);
        if tracks.is_empty() {
            self.status.set_text("Queue is empty");
            self.stack.set_visible_child_name("empty");
        } else {
            self.status.set_text(&format!(
                "{} in queue",
                crate::utils::text::count_label(tracks.len() as i64, "track", "tracks")
            ));
            self.stack.set_visible_child_name("list");
        }
    }

    pub fn selected_index(&self) -> Option<u32> {
        self.selected_indices().into_iter().next()
    }

    pub fn selected_indices(&self) -> Vec<u32> {
        let Some(model) = self.list.model() else {
            return Vec::new();
        };
        let mut indices = Vec::new();
        for index in 0..model.n_items() {
            if model.is_selected(index) {
                indices.push(index);
            }
        }
        indices
    }
    pub fn set_shuffle_active(&self, enabled: bool) {
        if enabled {
            self.shuffle.add_css_class("hd-active");
            self.shuffle
                .set_tooltip_text(Some("Shuffle is on — click to turn off"));
        } else {
            self.shuffle.remove_css_class("hd-active");
            self.shuffle.set_tooltip_text(Some("Toggle shuffle"));
        }
    }
}

impl Default for QueueView {
    fn default() -> Self {
        Self::new(&PlaybackHighlight::new())
    }
}

#[derive(Clone)]
pub struct NowPlayingView {
    pub widget: gtk::Box,
    pub stage: gtk::Overlay,
    pub background: gtk::Box,
    pub cover: Cover,
    pub title: gtk::Label,
    pub artist: gtk::Label,
    pub album: gtk::Label,
    pub back: gtk::Button,
    pub queue_button: gtk::Button,
    pub favorite: gtk::Button,
    pub shuffle: gtk::ToggleButton,
    pub repeat: gtk::Button,
    pub prev: gtk::Button,
    pub rewind: gtk::Button,
    pub play: gtk::Button,
    pub forward: gtk::Button,
    pub next: gtk::Button,
    pub seek: gtk::Scale,
    pub position: gtk::Label,
    pub duration: gtk::Label,
    pub volume: gtk::Scale,
    pub volume_box: gtk::Box,
    pub upnext_box: gtk::Box,
    pub upnext_title: gtk::Label,
    pub upnext_artist: gtk::Label,
    body: gtk::Box,
    info: gtk::Box,
    shown: Rc<RefCell<String>>,
    active: Rc<Cell<bool>>,
    duration_ms: Rc<Cell<u64>>,
}

impl NowPlayingView {
    pub fn new() -> Self {
        let cover = Cover::new(280, "audio-x-generic-symbolic", "hedaya-idle");
        cover.widget.add_css_class("hd-stage-cover");
        cover.widget.set_halign(gtk::Align::Center);
        cover.widget.set_valign(gtk::Align::Center);

        let back = widgets::icon_button("go-previous-symbolic", "Back");
        back.add_css_class("hd-stage-button");
        back.set_widget_name("now-playing-back");

        let queue_button =
            widgets::icon_button("media-playlist-consecutive-symbolic", "Open queue");
        queue_button.add_css_class("hd-stage-button");
        queue_button.set_widget_name("now-playing-queue");

        let eyebrow = gtk::Label::new(Some("NOW PLAYING"));
        eyebrow.set_xalign(0.0);
        eyebrow.add_css_class("hd-eyebrow");
        eyebrow.add_css_class("hd-stage-eyebrow");

        let title = gtk::Label::new(Some("Nothing playing"));
        title.set_xalign(0.0);
        title.set_wrap(true);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_lines(2);
        title.add_css_class("hd-stage-title");

        let artist = gtk::Label::new(Some(""));
        artist.set_xalign(0.0);
        artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        artist.add_css_class("hd-stage-artist");

        let album = gtk::Label::new(Some(""));
        album.set_xalign(0.0);
        album.set_ellipsize(gtk::pango::EllipsizeMode::End);
        album.add_css_class("hd-stage-album");

        let position = gtk::Label::new(Some("0:00"));
        position.add_css_class("hd-stage-time");
        position.add_css_class("hd-numeric");
        position.set_width_chars(4);
        position.set_xalign(1.0);
        widgets::apply_numerals(&position);

        let duration = gtk::Label::new(Some("0:00"));
        duration.add_css_class("hd-stage-time");
        duration.add_css_class("hd-numeric");
        duration.set_width_chars(4);
        duration.set_xalign(0.0);
        widgets::apply_numerals(&duration);

        let seek = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 1.0);
        seek.add_css_class("hd-scale-on-color");
        seek.set_hexpand(true);
        seek.set_draw_value(false);
        seek.set_sensitive(false);
        seek.set_tooltip_text(Some("Seek"));
        widgets::set_accessible(&seek, "Seek playback position", None);
        let timeline = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        timeline.set_valign(gtk::Align::Center);
        timeline.append(&position);
        timeline.append(&seek);
        timeline.append(&duration);

        let shuffle = gtk::ToggleButton::new();
        shuffle.set_icon_name("media-playlist-shuffle-symbolic");
        shuffle.add_css_class("hd-icon-button");
        shuffle.add_css_class("hd-stage-button");
        shuffle.set_tooltip_text(Some("Shuffle"));
        shuffle.set_widget_name("stage-shuffle");
        widgets::set_accessible(&shuffle, "Shuffle", None);

        let prev = widgets::icon_button("media-skip-backward-symbolic", "Previous (Left)");
        prev.add_css_class("hd-stage-button");
        let rewind = widgets::icon_button(
            "media-seek-backward-symbolic",
            "Rewind 10 seconds (Alt+Left)",
        );
        rewind.add_css_class("hd-stage-button");
        rewind.set_widget_name("stage-rewind");
        let play = widgets::icon_button("media-playback-start-symbolic", "Play (Space)");
        play.add_css_class("hd-stage-play");
        play.set_widget_name("stage-play");
        let forward = widgets::icon_button(
            "media-seek-forward-symbolic",
            "Forward 10 seconds (Alt+Right)",
        );
        forward.add_css_class("hd-stage-button");
        forward.set_widget_name("stage-forward");
        let next = widgets::icon_button("media-skip-forward-symbolic", "Next (Right)");
        next.add_css_class("hd-stage-button");

        let repeat = widgets::icon_button("media-playlist-repeat-symbolic", "Repeat off");
        repeat.add_css_class("hd-stage-button");
        repeat.set_widget_name("stage-repeat");

        let favorite = widgets::icon_button("non-starred-symbolic", "Add to favorites");
        favorite.add_css_class("hd-stage-favorite");
        favorite.set_widget_name("stage-favorite");
        favorite.set_sensitive(false);

        let transport = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        transport.set_halign(gtk::Align::Start);
        transport.set_valign(gtk::Align::Center);
        transport.append(&shuffle);
        transport.append(&prev);
        transport.append(&rewind);
        transport.append(&play);
        transport.append(&forward);
        transport.append(&next);
        transport.append(&repeat);
        transport.append(&favorite);

        let volume_icon = gtk::Image::from_icon_name("audio-volume-high-symbolic");
        volume_icon.set_pixel_size(18);
        volume_icon.add_css_class("hd-muted");
        let volume = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 1.0, 0.01);
        volume.add_css_class("hd-scale-on-color");
        volume.set_value(1.0);
        volume.set_draw_value(false);
        volume.set_size_request(130, -1);
        volume.set_valign(gtk::Align::Center);
        volume.set_tooltip_text(Some("Volume (Ctrl+Up / Ctrl+Down)"));
        widgets::set_accessible(&volume, "Volume", None);
        let volume_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        volume_box.set_valign(gtk::Align::Center);
        volume_box.set_halign(gtk::Align::Start);
        volume_box.append(&volume_icon);
        volume_box.append(&volume);

        let upnext_icon = gtk::Image::from_icon_name("media-skip-forward-symbolic");
        upnext_icon.set_pixel_size(18);
        upnext_icon.set_valign(gtk::Align::Center);
        let upnext_eyebrow = gtk::Label::new(Some("UP NEXT"));
        upnext_eyebrow.set_xalign(0.0);
        upnext_eyebrow.add_css_class("hd-eyebrow");
        upnext_eyebrow.add_css_class("hd-stage-upnext-eyebrow");
        let upnext_title = gtk::Label::new(Some(""));
        upnext_title.set_xalign(0.0);
        upnext_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        upnext_title.add_css_class("hd-stage-upnext-title");
        let upnext_artist = gtk::Label::new(Some(""));
        upnext_artist.set_xalign(0.0);
        upnext_artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        upnext_artist.add_css_class("hd-stage-upnext-artist");
        let upnext_text = gtk::Box::new(gtk::Orientation::Vertical, 1);
        upnext_text.set_hexpand(true);
        upnext_text.append(&upnext_eyebrow);
        upnext_text.append(&upnext_title);
        upnext_text.append(&upnext_artist);
        let upnext_box = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        upnext_box.add_css_class("hd-stage-upnext");
        upnext_box.append(&upnext_icon);
        upnext_box.append(&upnext_text);
        upnext_box.set_visible(false);

        let info = gtk::Box::new(gtk::Orientation::Vertical, 8);
        info.set_hexpand(true);
        info.set_valign(gtk::Align::Center);
        info.append(&eyebrow);
        info.append(&title);
        info.append(&artist);
        info.append(&album);
        timeline.set_margin_top(4);
        info.append(&timeline);
        transport.set_margin_top(4);
        info.append(&transport);
        info.append(&volume_box);
        upnext_box.set_margin_top(6);
        info.append(&upnext_box);

        let body = gtk::Box::new(gtk::Orientation::Horizontal, 36);
        body.set_vexpand(true);
        body.set_hexpand(true);
        body.set_valign(gtk::Align::Center);
        body.append(&cover.widget);
        body.append(&info);

        let top_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top_bar.append(&back);
        let top_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        top_spacer.set_hexpand(true);
        top_bar.append(&top_spacer);
        top_bar.append(&queue_button);

        let content = gtk::Box::new(gtk::Orientation::Vertical, 8);
        content.add_css_class("hd-stage-content");
        content.set_vexpand(true);
        content.set_hexpand(true);
        content.append(&top_bar);
        content.append(&body);

        let background = gtk::Box::new(gtk::Orientation::Vertical, 0);
        background.add_css_class("hd-stage");
        background.add_css_class("hd-gradient");
        background.add_css_class("hd-pal-4");
        background.set_hexpand(true);
        background.set_vexpand(true);

        let orb = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        orb.add_css_class("hd-stage-orb");
        orb.set_size_request(320, 320);
        orb.set_halign(gtk::Align::End);
        orb.set_valign(gtk::Align::Start);
        orb.set_margin_top(48);
        orb.set_can_target(false);
        let orb2 = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        orb2.add_css_class("hd-stage-orb");
        orb2.add_css_class("hd-stage-orb-2");
        orb2.set_size_request(220, 220);
        orb2.set_halign(gtk::Align::Start);
        orb2.set_valign(gtk::Align::End);
        orb2.set_margin_bottom(32);
        orb2.set_can_target(false);

        let stage = gtk::Overlay::new();
        stage.add_css_class("hd-stage-overlay");
        stage.set_vexpand(true);
        stage.set_hexpand(true);
        stage.set_overflow(gtk::Overflow::Hidden);
        stage.set_child(Some(&background));
        stage.add_overlay(&orb);
        stage.add_overlay(&orb2);
        stage.add_overlay(&content);

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("hd-page");
        widget.add_css_class("hd-now-playing");
        widget.set_vexpand(true);
        widget.append(&stage);

        Self {
            widget,
            stage,
            background,
            cover,
            title,
            artist,
            album,
            back,
            queue_button,
            favorite,
            shuffle,
            repeat,
            prev,
            rewind,
            play,
            forward,
            next,
            seek,
            position,
            duration,
            volume,
            volume_box,
            upnext_box,
            upnext_title,
            upnext_artist,
            body,
            info,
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
                self.album
                    .set_text(&format!("From {}", track.display_album()));
                let seed = widgets::track_seed(track);
                self.cover.set_seed(&seed);
                self.cover.set_artwork(track.artwork_path.as_deref());
                widgets::apply_palette_class(&self.background, &seed);
                self.favorite.set_sensitive(true);
                self.set_favorite(track.favorite);
                widgets::set_accessible(
                    &self.stage,
                    &format!(
                        "Now playing: {} by {} from {}",
                        track.display_title(),
                        track.display_artist(),
                        track.display_album()
                    ),
                    None,
                );
            }
            None => {
                self.title.set_text("Nothing playing");
                self.artist.set_text("");
                self.album.set_text("");
                self.cover.set_seed("hedaya-idle");
                self.cover.set_artwork(None);
                widgets::apply_palette_class(&self.background, "hedaya-idle");
                self.favorite.set_sensitive(false);
                self.set_favorite(false);
                self.set_up_next(None);
                widgets::set_accessible(&self.stage, "Nothing playing", None);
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

    pub fn set_shuffle(&self, enabled: bool) {
        if self.shuffle.is_active() != enabled {
            self.shuffle.set_active(enabled);
        }
    }

    pub fn set_volume(&self, volume: f64) {
        if (self.volume.value() - volume).abs() > 0.001 {
            self.volume.set_value(volume);
        }
    }

    pub fn set_up_next(&self, track: Option<&Track>) {
        match track {
            Some(track) => {
                self.upnext_title.set_text(track.display_title());
                self.upnext_artist.set_text(track.display_artist());
                self.upnext_box.set_visible(true);
            }
            None => {
                self.upnext_box.set_visible(false);
            }
        }
    }

    pub fn set_narrow(&self, narrow: bool) {
        if narrow {
            self.body.set_orientation(gtk::Orientation::Vertical);
            self.body.set_spacing(16);
            self.cover.resize(176);
            self.cover.widget.set_valign(gtk::Align::Center);
            self.volume_box.set_visible(false);
        } else {
            self.body.set_orientation(gtk::Orientation::Horizontal);
            self.body.set_spacing(36);
            self.cover.resize(280);
            self.volume_box.set_visible(true);
        }
        let _ = (
            &self.info,
            &self.repeat,
            &self.next,
            &self.prev,
            &self.rewind,
            &self.forward,
        );
    }
}

impl Default for NowPlayingView {
    fn default() -> Self {
        Self::new()
    }
}
