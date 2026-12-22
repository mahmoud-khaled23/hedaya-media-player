use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::library::search::SearchResults;
use crate::models::{Album, Artist, Playlist, Track};
use crate::ui::library_view::{empty_page, fill_store, selected_tracks, track_list_view};

#[derive(Clone)]
struct NamedWrap {
    kind: &'static str,
    title: String,
    subtitle: String,
    album: Option<Album>,
    artist: Option<Artist>,
    playlist: Option<Playlist>,
}

#[derive(Clone)]
pub struct SearchView {
    pub widget: gtk::Box,
    pub status: gtk::Label,
    pub clear_button: gtk::Button,
    pub track_list: gtk::ListView,
    pub track_store: gio::ListStore,
    pub match_list: gtk::ListView,
    pub match_store: gio::ListStore,
    pub empty: adw::StatusPage,
    pub stack: gtk::Stack,
}

impl SearchView {
    pub fn new() -> Self {
        let status = gtk::Label::new(Some("Search the library"));
        status.set_xalign(0.0);
        status.add_css_class("title-3");
        status.set_hexpand(true);
        let clear_button = gtk::Button::with_label("Clear Search");
        clear_button.set_tooltip_text(Some("Clear search and return to the library"));

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&status);
        header.append(&clear_button);

        let match_store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let match_selection = gtk::SingleSelection::new(Some(match_store.clone()));
        let match_factory = gtk::SignalListItemFactory::new();
        match_factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
            row.set_margin_top(6);
            row.set_margin_bottom(6);
            row.set_margin_start(8);
            row.set_margin_end(8);
            let title = gtk::Label::new(None);
            title.set_xalign(0.0);
            title.set_widget_name("title");
            let subtitle = gtk::Label::new(None);
            subtitle.set_xalign(0.0);
            subtitle.add_css_class("dim-label");
            subtitle.set_widget_name("subtitle");
            row.append(&title);
            row.append(&subtitle);
            item.set_child(Some(&row));
        });
        match_factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let Some(row) = item.child().and_downcast::<gtk::Box>() else {
                return;
            };
            let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            let entry = obj.borrow::<NamedWrap>();
            set_label(&row, "title", &entry.title);
            set_label(
                &row,
                "subtitle",
                &format!("{} · {}", entry.kind, entry.subtitle),
            );
        });
        let match_list = gtk::ListView::new(Some(match_selection), Some(match_factory));
        match_list.set_vexpand(false);
        let match_scroll = gtk::ScrolledWindow::builder()
            .min_content_height(140)
            .max_content_height(220)
            .child(&match_list)
            .build();

        let (track_list, track_store) = track_list_view();
        let track_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&track_list)
            .build();

        let results = gtk::Box::new(gtk::Orientation::Vertical, 8);
        let matches_label = gtk::Label::new(Some("Albums, artists, and playlists"));
        matches_label.set_xalign(0.0);
        matches_label.add_css_class("heading");
        let tracks_label = gtk::Label::new(Some("Tracks"));
        tracks_label.set_xalign(0.0);
        tracks_label.add_css_class("heading");
        results.append(&matches_label);
        results.append(&match_scroll);
        results.append(&tracks_label);
        results.append(&track_scroll);

        let empty = empty_page(
            "system-search-symbolic",
            "No results",
            "No tracks, albums, artists, or playlists match this search.",
        );
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&results, Some("results"));
        stack.add_named(&empty, Some("empty"));

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.set_margin_top(12);
        widget.set_margin_bottom(12);
        widget.set_margin_start(12);
        widget.set_margin_end(12);
        widget.append(&header);
        widget.append(&stack);

        Self {
            widget,
            status,
            clear_button,
            track_list,
            track_store,
            match_list,
            match_store,
            empty,
            stack,
        }
    }

    pub fn set_results(&self, query: &str, results: &SearchResults) {
        self.match_store.remove_all();
        for album in &results.albums {
            self.match_store
                .append(&glib::BoxedAnyObject::new(NamedWrap {
                    kind: "Album",
                    title: album.name.clone(),
                    subtitle: format!(
                        "{} · {}",
                        album.artist,
                        crate::utils::text::count_label(album.track_count, "track", "tracks")
                    ),
                    album: Some(album.clone()),
                    artist: None,
                    playlist: None,
                }));
        }
        for artist in &results.artists {
            self.match_store
                .append(&glib::BoxedAnyObject::new(NamedWrap {
                    kind: "Artist",
                    title: artist.name.clone(),
                    subtitle: format!(
                        "{} · {}",
                        crate::utils::text::count_label(artist.album_count, "album", "albums"),
                        crate::utils::text::count_label(artist.track_count, "track", "tracks")
                    ),
                    album: None,
                    artist: Some(artist.clone()),
                    playlist: None,
                }));
        }
        for playlist in &results.playlists {
            self.match_store
                .append(&glib::BoxedAnyObject::new(NamedWrap {
                    kind: "Playlist",
                    title: playlist.name.clone(),
                    subtitle: crate::utils::text::count_label(
                        playlist.track_count,
                        "track",
                        "tracks",
                    ),
                    album: None,
                    artist: None,
                    playlist: Some(playlist.clone()),
                }));
        }
        fill_store(&self.track_store, &results.tracks);
        if results.is_empty() {
            self.status.set_text(&format!("No results for “{query}”"));
            self.empty
                .set_description(Some(&format!("Nothing matched “{query}”.")));
            self.stack.set_visible_child_name("empty");
        } else {
            let track_summary = if results.tracks_truncated {
                format!(
                    "Showing {} of {} matching tracks",
                    results.tracks.len(),
                    results.track_match_count
                )
            } else {
                crate::utils::text::count_label(results.tracks.len() as i64, "track", "tracks")
            };
            self.status.set_text(&format!(
                "{track_summary} · {} · {} · {}",
                crate::utils::text::count_label(results.albums.len() as i64, "album", "albums"),
                crate::utils::text::count_label(results.artists.len() as i64, "artist", "artists"),
                crate::utils::text::count_label(
                    results.playlists.len() as i64,
                    "playlist",
                    "playlists"
                )
            ));
            self.stack.set_visible_child_name("results");
        }
    }

    pub fn selected_tracks(&self) -> Vec<Track> {
        selected_tracks(&self.track_list)
    }

    pub fn selected_match(&self) -> Option<(Option<Album>, Option<Artist>, Option<Playlist>)> {
        let selection = self
            .match_list
            .model()?
            .downcast::<gtk::SingleSelection>()
            .ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let entry = boxed.borrow::<NamedWrap>();
        Some((
            entry.album.clone(),
            entry.artist.clone(),
            entry.playlist.clone(),
        ))
    }
}

impl Default for SearchView {
    fn default() -> Self {
        Self::new()
    }
}

fn set_label(container: &gtk::Box, name: &str, text: &str) {
    let mut child = container.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                label.set_text(text);
            }
            return;
        }
        child = widget.next_sibling();
    }
}
