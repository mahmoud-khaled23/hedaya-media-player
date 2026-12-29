use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::Track;
use crate::ui::playback_highlight::PlaybackHighlight;
use crate::ui::widgets::{self, Cover};
use crate::utils::time::format_duration_ms;

#[derive(Clone)]
pub struct LibraryView {
    pub widget: gtk::Box,
    pub search: gtk::SearchEntry,
    pub sort: gtk::DropDown,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub status: gtk::Label,
    pub empty: adw::StatusPage,
    pub stack: gtk::Stack,
    pub play_btn: gtk::Button,
    pub play_next_btn: gtk::Button,
    pub queue_btn: gtk::Button,
    pub playlist_btn: gtk::Button,
    pub favorite_btn: gtk::Button,
}

impl LibraryView {
    pub fn new(highlight: &PlaybackHighlight) -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Filter library"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Filter by title, artist, or album"));
        search.add_css_class("hd-search");
        search.set_widget_name("library-search");

        let sort = gtk::DropDown::from_strings(&["Title", "Artist", "Album", "Date Added"]);
        sort.set_tooltip_text(Some("Sort tracks"));
        sort.set_valign(gtk::Align::Center);

        let status = gtk::Label::new(Some("No tracks yet"));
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
            "folder-music-symbolic",
            "No music in the library",
            "Add a music folder to start listening. Hedaya indexes files in place and never moves or deletes them.",
        );

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&shell, Some("list"));
        stack.add_named(&empty, Some("empty"));
        stack.set_visible_child_name("empty");

        let play_btn = action_button("Play", "Play the selected tracks");
        let play_next_btn = action_button("Play Next", "Play the selected tracks next");
        let queue_btn = action_button("Add to Queue", "Add the selected tracks to the queue");
        let playlist_btn =
            action_button("Add to Playlist", "Add the selected tracks to a playlist");
        let favorite_btn = action_button(
            "Favorite",
            "Add or remove the selected tracks from favorites",
        );
        play_btn.add_css_class("suggested-action");
        play_btn.add_css_class("hd-primary");

        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        controls.append(&search);
        controls.append(&sort);

        let actions = gtk::FlowBox::new();
        actions.add_css_class("hd-action-flow");
        actions.set_selection_mode(gtk::SelectionMode::None);
        actions.set_max_children_per_line(5);
        actions.set_min_children_per_line(1);
        actions.set_column_spacing(8);
        actions.set_row_spacing(6);
        actions.set_halign(gtk::Align::Start);
        actions.append(&play_btn);
        actions.append(&play_next_btn);
        actions.append(&queue_btn);
        actions.append(&playlist_btn);
        actions.append(&favorite_btn);

        let heading = widgets::page_heading(
            "Library",
            "Every track Hedaya has indexed, sorted your way.",
        );

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("hd-page");
        widget.set_vexpand(true);
        widget.append(&heading);
        widget.append(&controls);
        widget.append(&actions);
        widget.append(&status);
        widget.append(&stack);

        Self {
            widget,
            search,
            sort,
            list,
            store,
            status,
            empty,
            stack,
            play_btn,
            play_next_btn,
            queue_btn,
            playlist_btn,
            favorite_btn,
        }
    }

    /// Marks this view as embedded inside the Discover page: removes the
    /// duplicate page padding/heading and uses the compact icon-less empty
    /// state so it fits beneath the Bento hero.
    pub fn set_embedded(&self) {
        self.widget.remove_css_class("hd-page");
        self.widget.add_css_class("hd-embedded");
        if let Some(heading) = widgets::find_named::<gtk::Box>(&self.widget, "page-heading") {
            heading.set_visible(false);
        }
        self.empty.set_icon_name(None::<&str>);
    }

    fn set_empty_icon(&self, icon: &str) {
        // Check the widget class rather than a per-clone flag: `LibraryView`
        // is cloned into both `Widgets` and `DiscoverView`, and only the GTK
        // object state is shared between those handles.
        if self.widget.has_css_class("hd-embedded") {
            self.empty.set_icon_name(None::<&str>);
        } else {
            self.empty.set_icon_name(Some(icon));
        }
    }

    pub fn set_tracks(&self, tracks: &[Track], query: &str, has_folders: bool) {
        fill_store(&self.store, tracks);
        let count = tracks.len();
        self.status.set_text(&match count {
            0 => "No tracks".to_string(),
            1 => "1 track".to_string(),
            n => format!("{n} tracks"),
        });
        if count == 0 {
            if !query.trim().is_empty() {
                self.set_empty_icon("system-search-symbolic");
                self.empty.set_title("No matching tracks");
                self.empty
                    .set_description(Some("Try a different title, artist, or album."));
            } else if !has_folders {
                self.set_empty_icon("folder-music-symbolic");
                self.empty.set_title("Add your music");
                self.empty.set_description(Some(
                    "Choose a music folder to build your library. Hedaya reads files in place and never changes them.",
                ));
            } else {
                self.set_empty_icon("audio-x-generic-symbolic");
                self.empty.set_title("Library is empty");
                self.empty.set_description(Some(
                    "The registered folders have no supported audio files yet. Rescan after adding music.",
                ));
            }
            self.stack.set_visible_child_name("empty");
        } else {
            self.stack.set_visible_child_name("list");
        }
    }

    pub fn selected_track(&self) -> Option<Track> {
        selected_tracks(&self.list).into_iter().next()
    }

    pub fn selected_tracks(&self) -> Vec<Track> {
        selected_tracks(&self.list)
    }
}

impl Default for LibraryView {
    fn default() -> Self {
        Self::new(&PlaybackHighlight::new())
    }
}

pub fn track_list_view(highlight: &PlaybackHighlight) -> (gtk::ListView, gio::ListStore) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let selection = gtk::MultiSelection::new(Some(store.clone()));
    let list = gtk::ListView::new(Some(selection), Some(track_factory(highlight)));
    list.add_css_class("hd-track-list");
    list.set_vexpand(true);
    list.set_single_click_activate(false);
    highlight.register(&list);
    (list, store)
}

pub fn fill_store(store: &gio::ListStore, tracks: &[Track]) {
    store.remove_all();
    for track in tracks {
        store.append(&glib::BoxedAnyObject::new(track.clone()));
    }
}

pub fn selected_tracks(list: &gtk::ListView) -> Vec<Track> {
    let Some(model) = list.model() else {
        return Vec::new();
    };
    let mut tracks = Vec::new();
    for index in 0..model.n_items() {
        if !model.is_selected(index) {
            continue;
        }
        if let Some(track) = track_at(&model, index) {
            tracks.push(track);
        }
    }
    tracks
}

pub fn track_at_position(list: &gtk::ListView, position: u32) -> Option<Track> {
    let model = list.model()?;
    track_at(&model, position)
}

fn track_at(model: &gtk::SelectionModel, position: u32) -> Option<Track> {
    let item = model.item(position)?;
    let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
    let track = boxed.borrow::<Track>().clone();
    Some(track)
}

pub fn clear_selection(list: &gtk::ListView) {
    if let Some(model) = list.model() {
        model.unselect_all();
    }
}

pub fn tracks_from_store(store: &gio::ListStore) -> Vec<Track> {
    let mut tracks = Vec::new();
    for i in 0..store.n_items() {
        if let Some(obj) = store.item(i).and_downcast::<glib::BoxedAnyObject>() {
            tracks.push(obj.borrow::<Track>().clone());
        }
    }
    tracks
}

pub fn track_factory(highlight: &PlaybackHighlight) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.add_css_class("track-row");

        let cover = Cover::new(44, "audio-x-generic-symbolic", "hedaya-track");
        cover.widget.add_css_class("hd-track-art");
        cover.widget.set_halign(gtk::Align::Center);
        cover.widget.set_valign(gtk::Align::Center);

        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        let title = gtk::Label::new(None);
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_widget_name("title");
        title.add_css_class("hd-track-title");
        let subtitle = gtk::Label::new(None);
        subtitle.set_xalign(0.0);
        subtitle.add_css_class("hd-track-subtitle");
        subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
        subtitle.set_widget_name("subtitle");
        text.append(&title);
        text.append(&subtitle);

        let playing_indicator = gtk::Image::from_icon_name("media-playback-start-symbolic");
        playing_indicator.set_widget_name("playing-indicator");
        playing_indicator.add_css_class("hd-playing-indicator");
        playing_indicator.set_pixel_size(15);
        playing_indicator.set_size_request(18, 18);
        playing_indicator.set_valign(gtk::Align::Center);
        playing_indicator.set_halign(gtk::Align::Center);
        playing_indicator.set_opacity(0.0);
        playing_indicator.set_can_target(false);

        let favorite = gtk::Image::from_icon_name("starred-symbolic");
        favorite.set_widget_name("favorite");
        favorite.add_css_class("hd-track-fav");
        favorite.set_pixel_size(14);
        favorite.set_tooltip_text(Some("Favorite"));
        favorite.set_valign(gtk::Align::Center);
        favorite.set_visible(false);

        let duration = gtk::Label::new(None);
        duration.add_css_class("hd-track-duration");
        duration.add_css_class("hd-numeric");
        duration.set_widget_name("duration");
        duration.set_width_chars(5);
        duration.set_xalign(1.0);
        duration.set_valign(gtk::Align::Center);
        widgets::apply_numerals(&duration);

        row.append(&cover.widget);
        row.append(&text);
        row.append(&playing_indicator);
        row.append(&favorite);
        row.append(&duration);
        item.set_child(Some(&row));
        item.set_activatable(true);
    });

    let highlight = highlight.clone();
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let Some(row) = item.child().and_downcast::<gtk::Box>() else {
            return;
        };
        let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
            return;
        };
        let track = obj.borrow::<Track>();
        row.set_widget_name(&format!("pos-{}", item.position()));
        let seed = widgets::track_seed(&track);
        widgets::set_cover_artwork(&row, track.artwork_path.as_deref(), Some(&seed), 72);
        if let Some(title) = find_named::<gtk::Label>(&row, "title") {
            title.set_text(track.display_title());
        }
        if let Some(subtitle) = find_named::<gtk::Label>(&row, "subtitle") {
            let format = if track.format.trim().is_empty() {
                "Unknown format".to_string()
            } else {
                track.format.clone()
            };
            if track.last_played > 0 {
                subtitle.set_text(&format!(
                    "{} · {} · Last played {}",
                    track.display_artist(),
                    track.display_album(),
                    crate::utils::time::format_unix(track.last_played)
                ));
            } else {
                subtitle.set_text(&format!(
                    "{} · {} · {}",
                    track.display_artist(),
                    track.display_album(),
                    format
                ));
            }
        }
        if let Some(duration) = find_named::<gtk::Label>(&row, "duration") {
            duration.set_text(&format_duration_ms(Some(track.duration_ms)));
        }
        if let Some(favorite) = find_named::<gtk::Image>(&row, "favorite") {
            favorite.set_visible(track.favorite);
        }
        row.set_tooltip_text(Some(&format!(
            "{}\n{}\n{}",
            track.display_title(),
            track.display_artist(),
            track.path
        )));
        widgets::set_accessible(
            &row,
            &format!(
                "{} by {} from {}",
                track.display_title(),
                track.display_artist(),
                track.display_album()
            ),
            Some(&track.path),
        );
        highlight.apply_row(&row, &track);
    });
    factory
}

pub fn bind_artwork(row: &gtk::Box, path: Option<&str>) {
    widgets::set_cover_artwork(row, path, None, 72);
}

pub fn empty_page(icon: &str, title: &str, description: &str) -> adw::StatusPage {
    let page = adw::StatusPage::builder()
        .icon_name(icon)
        .title(title)
        .description(description)
        .vexpand(true)
        .build();
    widgets::style_status_page(&page);
    page
}

pub fn action_button(label: &str, tooltip: &str) -> gtk::Button {
    widgets::label_button(label, tooltip)
}

pub fn find_named<T: IsA<gtk::Widget> + glib::types::StaticType>(
    container: &gtk::Box,
    name: &str,
) -> Option<T> {
    widgets::find_named(container, name)
}
