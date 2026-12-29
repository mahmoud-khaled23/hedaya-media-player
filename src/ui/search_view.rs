use std::cell::RefCell;
use std::rc::Rc;

use gtk::gio;
use gtk::prelude::*;
use libadwaita as adw;

use crate::library::search::SearchResults;
use crate::models::{Album, Artist, Playlist, Track};
use crate::ui::library_view::{empty_page, fill_store, selected_tracks, track_list_view};
use crate::ui::playback_highlight::PlaybackHighlight;
use crate::ui::widgets::{self, Cover};
use crate::utils::text::count_label;

#[derive(Debug, Clone)]
pub enum SearchTarget {
    Album(Album),
    Artist(Artist),
    Playlist(Playlist),
}

type OpenCallback = Rc<dyn Fn(SearchTarget)>;
type OnOpenSlot = Rc<RefCell<Option<OpenCallback>>>;

#[derive(Clone)]
pub struct SearchView {
    pub widget: gtk::Box,
    pub status: gtk::Label,
    pub clear_button: gtk::Button,
    pub track_list: gtk::ListView,
    pub track_store: gio::ListStore,
    pub empty: adw::StatusPage,
    pub stack: gtk::Stack,
    matches_scroll: gtk::ScrolledWindow,
    albums_section: gtk::Box,
    albums_flow: gtk::FlowBox,
    artists_section: gtk::Box,
    artists_flow: gtk::FlowBox,
    playlists_section: gtk::Box,
    playlists_flow: gtk::FlowBox,
    tracks_section: gtk::Box,
    notice: gtk::Label,
    on_open: OnOpenSlot,
}

impl SearchView {
    pub fn new(highlight: &PlaybackHighlight) -> Self {
        let heading = widgets::page_heading(
            "Search",
            "Tracks, albums, artists, and playlists from your library.",
        );

        let status = gtk::Label::new(Some("Search the library"));
        status.set_xalign(0.0);
        status.add_css_class("hd-status");
        status.add_css_class("hd-caption");
        status.set_hexpand(true);
        status.set_wrap(true);
        widgets::apply_numerals(&status);

        let clear_button = gtk::Button::with_label("Clear Search");
        clear_button.add_css_class("hd-button");
        clear_button.set_tooltip_text(Some("Clear search and return to the library"));
        clear_button.set_valign(gtk::Align::Center);
        clear_button.set_widget_name("clear-search");

        let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        header_row.append(&status);
        header_row.append(&clear_button);

        let prompt = adw::StatusPage::builder()
            .icon_name("system-search-symbolic")
            .title("Search your library")
            .description(
                "Type in the search bar above to find tracks, albums, artists, and playlists.",
            )
            .vexpand(true)
            .build();
        widgets::style_status_page(&prompt);

        let (albums_section, albums_flow) = result_section("Albums", "media-optical-symbolic");
        let (artists_section, artists_flow) = result_section("Artists", "avatar-default-symbolic");
        let (playlists_section, playlists_flow) =
            result_section("Playlists", "media-playlist-consecutive-symbolic");

        let matches_box = gtk::Box::new(gtk::Orientation::Vertical, 10);
        matches_box.append(&albums_section);
        matches_box.append(&artists_section);
        matches_box.append(&playlists_section);

        let matches_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .max_content_height(300)
            .min_content_height(0)
            .propagate_natural_height(true)
            .vexpand(false)
            .child(&matches_box)
            .build();

        let tracks_label = gtk::Label::new(Some("Tracks"));
        tracks_label.set_xalign(0.0);
        tracks_label.add_css_class("hd-section-label");

        let notice = gtk::Label::new(None);
        notice.set_xalign(0.0);
        notice.set_wrap(true);
        notice.add_css_class("hd-notice");
        notice.set_visible(false);

        let (track_list, track_store) = track_list_view(highlight);
        let track_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&track_list)
            .build();
        let track_shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        track_shell.add_css_class("hd-list-shell");
        track_shell.set_vexpand(true);
        track_shell.append(&track_scroll);

        let tracks_section = gtk::Box::new(gtk::Orientation::Vertical, 8);
        tracks_section.set_vexpand(true);
        tracks_section.append(&tracks_label);
        tracks_section.append(&notice);
        tracks_section.append(&track_shell);

        let results = gtk::Box::new(gtk::Orientation::Vertical, 12);
        results.add_css_class("hd-search-results");
        results.set_vexpand(true);
        results.append(&matches_scroll);
        results.append(&tracks_section);

        let empty = empty_page(
            "system-search-symbolic",
            "No results",
            "No tracks, albums, artists, or playlists match this search.",
        );
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&prompt, Some("prompt"));
        stack.add_named(&results, Some("results"));
        stack.add_named(&empty, Some("empty"));
        stack.set_visible_child_name("prompt");

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("hd-page");
        widget.add_css_class("hd-search-page");
        widget.set_vexpand(true);
        widget.append(&heading);
        widget.append(&header_row);
        widget.append(&stack);

        Self {
            widget,
            status,
            clear_button,
            track_list,
            track_store,
            empty,
            stack,
            matches_scroll,
            albums_section,
            albums_flow,
            artists_section,
            artists_flow,
            playlists_section,
            playlists_flow,
            tracks_section,
            notice,
            on_open: Rc::new(RefCell::new(None)),
        }
    }

    pub fn set_on_open<F>(&self, callback: F)
    where
        F: Fn(SearchTarget) + 'static,
    {
        *self.on_open.borrow_mut() = Some(Rc::new(callback));
    }

    pub fn reset(&self) {
        self.status.set_text("Search the library");
        self.albums_flow.remove_all();
        self.artists_flow.remove_all();
        self.playlists_flow.remove_all();
        self.track_store.remove_all();
        self.notice.set_visible(false);
        self.stack.set_visible_child_name("prompt");
    }

    pub fn set_results(&self, query: &str, results: &SearchResults) {
        self.albums_flow.remove_all();
        self.artists_flow.remove_all();
        self.playlists_flow.remove_all();

        for album in &results.albums {
            let seed = widgets::album_seed(&album.name, &album.artist);
            let cover = Cover::new(44, "media-optical-symbolic", &seed);
            cover.widget.add_css_class("hd-row-cover");
            cover.set_artwork(album.artwork_path.as_deref());
            let meta = format!(
                "{} · {}",
                album.artist,
                count_label(album.track_count, "track", "tracks")
            );
            let label = format!("Open album {} by {}", album.name, album.artist);
            let button = result_card(
                &cover,
                &album.name,
                &meta,
                &label,
                SearchTarget::Album(album.clone()),
                &self.on_open,
            );
            self.albums_flow.append(&button);
        }

        for artist in &results.artists {
            let seed = widgets::artist_seed(&artist.name);
            let cover = Cover::new(44, "avatar-default-symbolic", &seed);
            cover.widget.add_css_class("hd-row-cover");
            cover.widget.add_css_class("hd-avatar");
            cover.set_artwork(artist.artwork_path.as_deref());
            let meta = format!(
                "{} · {}",
                count_label(artist.album_count, "album", "albums"),
                count_label(artist.track_count, "track", "tracks")
            );
            let label = format!("Open artist {}", artist.name);
            let button = result_card(
                &cover,
                &artist.name,
                &meta,
                &label,
                SearchTarget::Artist(artist.clone()),
                &self.on_open,
            );
            self.artists_flow.append(&button);
        }

        for playlist in &results.playlists {
            let seed = widgets::playlist_seed(&playlist.name);
            let cover = Cover::new(44, "media-playlist-consecutive-symbolic", &seed);
            cover.widget.add_css_class("hd-row-cover");
            let meta = count_label(playlist.track_count, "track", "tracks");
            let label = format!("Open playlist {}", playlist.name);
            let button = result_card(
                &cover,
                &playlist.name,
                &meta,
                &label,
                SearchTarget::Playlist(playlist.clone()),
                &self.on_open,
            );
            self.playlists_flow.append(&button);
        }

        fill_store(&self.track_store, &results.tracks);

        let has_album = !results.albums.is_empty();
        let has_artist = !results.artists.is_empty();
        let has_playlist = !results.playlists.is_empty();
        let has_cards = has_album || has_artist || has_playlist;
        let has_tracks = !results.tracks.is_empty();

        self.albums_section.set_visible(has_album);
        self.artists_section.set_visible(has_artist);
        self.playlists_section.set_visible(has_playlist);
        self.matches_scroll.set_visible(has_cards);
        self.tracks_section.set_visible(has_tracks);

        if results.is_empty() {
            self.status.set_text(&format!("No results for “{query}”"));
            self.empty
                .set_description(Some(&format!("Nothing matched “{query}”.")));
            self.notice.set_visible(false);
            self.stack.set_visible_child_name("empty");
            return;
        }

        if results.tracks_truncated {
            self.notice.set_text(&format!(
                "Showing {} of {} matching tracks — refine your search to see more.",
                results.tracks.len(),
                results.track_match_count
            ));
            self.notice.set_visible(true);
        } else {
            self.notice.set_visible(false);
        }

        let track_summary = if results.tracks_truncated {
            format!(
                "Showing {} of {} matching tracks",
                results.tracks.len(),
                results.track_match_count
            )
        } else {
            count_label(results.tracks.len() as i64, "track", "tracks")
        };
        self.status.set_text(&format!(
            "{track_summary} · {} · {} · {}",
            count_label(results.albums.len() as i64, "album", "albums"),
            count_label(results.artists.len() as i64, "artist", "artists"),
            count_label(results.playlists.len() as i64, "playlist", "playlists")
        ));
        self.stack.set_visible_child_name("results");
    }

    pub fn selected_tracks(&self) -> Vec<Track> {
        selected_tracks(&self.track_list)
    }
}

impl Default for SearchView {
    fn default() -> Self {
        Self::new(&PlaybackHighlight::new())
    }
}

fn result_section(title: &str, icon_name: &str) -> (gtk::Box, gtk::FlowBox) {
    let label = gtk::Label::new(Some(title));
    label.set_xalign(0.0);
    label.add_css_class("hd-section-label");
    let _ = icon_name;

    let flow = gtk::FlowBox::new();
    flow.add_css_class("hd-result-flow");
    flow.set_selection_mode(gtk::SelectionMode::None);
    flow.set_homogeneous(false);
    flow.set_max_children_per_line(3);
    flow.set_min_children_per_line(1);
    flow.set_column_spacing(8);
    flow.set_row_spacing(8);
    flow.set_halign(gtk::Align::Start);

    let section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    section.append(&label);
    section.append(&flow);
    (section, flow)
}

fn result_card(
    cover: &Cover,
    title: &str,
    meta: &str,
    accessible: &str,
    target: SearchTarget,
    on_open: &OnOpenSlot,
) -> gtk::Button {
    let title_label = gtk::Label::new(Some(title));
    title_label.set_xalign(0.0);
    title_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    title_label.add_css_class("hd-result-title");
    let meta_label = gtk::Label::new(Some(meta));
    meta_label.set_xalign(0.0);
    meta_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    meta_label.add_css_class("hd-result-meta");

    let text = gtk::Box::new(gtk::Orientation::Vertical, 1);
    text.set_hexpand(true);
    text.set_valign(gtk::Align::Center);
    text.append(&title_label);
    text.append(&meta_label);

    let content = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    content.append(&cover.widget);
    content.append(&text);

    let button = gtk::Button::new();
    button.set_child(Some(&content));
    button.add_css_class("hd-result-card");
    button.set_size_request(248, -1);
    button.set_tooltip_text(Some(accessible));
    widgets::set_accessible(&button, accessible, None);

    let on_open = on_open.clone();
    button.connect_clicked(move |_| {
        if let Some(callback) = on_open.borrow().as_ref() {
            callback(target.clone());
        }
    });
    button
}
