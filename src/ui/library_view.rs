use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::Track;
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
    pub fn new() -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Filter library"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Filter by title, artist, or album"));

        let sort = gtk::DropDown::from_strings(&["Title", "Artist", "Album", "Date Added"]);
        sort.set_tooltip_text(Some("Sort tracks"));

        let status = gtk::Label::new(Some("No tracks yet"));
        status.set_xalign(0.0);
        status.add_css_class("dim-label");

        let (list, store) = track_list_view();

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();

        let empty = empty_page(
            "folder-music-symbolic",
            "No music in the library",
            "Add a music folder to start listening. Hedaya indexes files in place and never moves or deletes them.",
        );

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&scrolled, Some("list"));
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

        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        controls.append(&search);
        controls.append(&sort);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&play_btn);
        actions.append(&play_next_btn);
        actions.append(&queue_btn);
        actions.append(&playlist_btn);
        actions.append(&favorite_btn);

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.set_margin_top(12);
        widget.set_margin_bottom(12);
        widget.set_margin_start(12);
        widget.set_margin_end(12);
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
                self.empty.set_icon_name(Some("system-search-symbolic"));
                self.empty.set_title("No matching tracks");
                self.empty
                    .set_description(Some("Try a different title, artist, or album."));
            } else if !has_folders {
                self.empty.set_icon_name(Some("folder-music-symbolic"));
                self.empty.set_title("Add your music");
                self.empty.set_description(Some(
                    "Choose a music folder to build your library. Hedaya reads files in place and never changes them.",
                ));
            } else {
                self.empty.set_icon_name(Some("audio-x-generic-symbolic"));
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
        Self::new()
    }
}

pub fn track_list_view() -> (gtk::ListView, gio::ListStore) {
    let store = gio::ListStore::new::<glib::BoxedAnyObject>();
    let selection = gtk::MultiSelection::new(Some(store.clone()));
    let list = gtk::ListView::new(Some(selection), Some(track_factory()));
    list.add_css_class("boxed-list");
    list.set_vexpand(true);
    list.set_single_click_activate(false);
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

pub fn track_factory() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_margin_top(6);
        row.set_margin_bottom(6);
        row.set_margin_start(8);
        row.set_margin_end(8);
        row.add_css_class("track-row");

        let art = gtk::Picture::new();
        art.set_size_request(40, 40);
        art.set_content_fit(gtk::ContentFit::Cover);
        art.set_can_shrink(true);
        art.add_css_class("artwork");
        art.set_widget_name("art");

        let fallback = gtk::Image::from_icon_name("audio-x-generic-symbolic");
        fallback.set_pixel_size(28);
        fallback.set_widget_name("art-fallback");
        fallback.set_visible(false);

        let art_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        art_box.set_size_request(40, 40);
        art_box.set_halign(gtk::Align::Center);
        art_box.set_valign(gtk::Align::Center);
        art_box.append(&art);
        art_box.append(&fallback);
        art_box.set_widget_name("art-box");

        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        let title = gtk::Label::new(None);
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_widget_name("title");
        title.add_css_class("heading");
        let subtitle = gtk::Label::new(None);
        subtitle.set_xalign(0.0);
        subtitle.add_css_class("dim-label");
        subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
        subtitle.set_widget_name("subtitle");
        text.append(&title);
        text.append(&subtitle);

        let favorite = gtk::Image::from_icon_name("starred-symbolic");
        favorite.set_widget_name("favorite");
        favorite.set_tooltip_text(Some("Favorite"));
        favorite.set_visible(false);

        let duration = gtk::Label::new(None);
        duration.add_css_class("dim-label");
        duration.set_widget_name("duration");
        duration.set_width_chars(5);
        duration.set_xalign(1.0);

        row.append(&art_box);
        row.append(&text);
        row.append(&favorite);
        row.append(&duration);
        item.set_child(Some(&row));
        item.set_activatable(true);
    });

    factory.connect_bind(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let Some(row) = item.child().and_downcast::<gtk::Box>() else {
            return;
        };
        let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
            return;
        };
        let track = obj.borrow::<Track>();
        row.set_widget_name(&format!("pos-{}", item.position()));
        bind_artwork(&row, track.artwork_path.as_deref());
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
    });
    factory
}

pub fn bind_artwork(row: &gtk::Box, path: Option<&str>) {
    let art = find_named::<gtk::Picture>(row, "art");
    let fallback = find_named::<gtk::Image>(row, "art-fallback");
    let exists = path
        .map(|path| std::path::Path::new(path).exists())
        .unwrap_or(false);
    if let (Some(art), Some(path)) = (art.as_ref(), path) {
        if exists {
            art.set_filename(Some(path));
            art.set_visible(true);
            if let Some(fallback) = fallback {
                fallback.set_visible(false);
            }
            return;
        }
    }
    if let Some(art) = art {
        art.set_visible(false);
        art.set_filename(None::<&str>);
    }
    if let Some(fallback) = fallback {
        fallback.set_visible(true);
    }
}

pub fn empty_page(icon: &str, title: &str, description: &str) -> adw::StatusPage {
    adw::StatusPage::builder()
        .icon_name(icon)
        .title(title)
        .description(description)
        .vexpand(true)
        .build()
}

pub fn action_button(label: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.set_tooltip_text(Some(tooltip));
    button
}

pub fn find_named<T: IsA<gtk::Widget> + glib::types::StaticType>(
    container: &gtk::Box,
    name: &str,
) -> Option<T> {
    let mut child = container.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            return widget.downcast::<T>().ok();
        }
        if let Some(inner) = widget.downcast_ref::<gtk::Box>() {
            if let Some(found) = find_named::<T>(inner, name) {
                return Some(found);
            }
        }
        child = widget.next_sibling();
    }
    None
}
