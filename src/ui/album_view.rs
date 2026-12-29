use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::{Album, Track};
use crate::ui::library_view::{empty_page, fill_store, selected_tracks, track_list_view};
use crate::ui::playback_highlight::PlaybackHighlight;
use crate::ui::widgets::{self, Cover};
use crate::utils::text::count_label;

#[derive(Clone)]
pub struct AlbumView {
    pub widget: gtk::Stack,
    pub grid: gtk::GridView,
    pub store: gio::ListStore,
    pub search: gtk::SearchEntry,
    pub detail_title: gtk::Label,
    pub detail_meta: gtk::Label,
    pub detail_art: gtk::Picture,
    pub detail_list: gtk::ListView,
    pub detail_store: gio::ListStore,
    pub back: gtk::Button,
    pub empty: adw::StatusPage,
    pub browse_stack: gtk::Stack,
    pub banner: gtk::Box,
    pub detail_cover: Cover,
}

impl AlbumView {
    pub fn new(highlight: &PlaybackHighlight) -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Filter albums"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Filter albums by name or artist"));
        search.add_css_class("hd-search");
        search.set_size_request(320, -1);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        selection.set_autoselect(false);
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let card = gtk::Box::new(gtk::Orientation::Vertical, 5);
            card.set_size_request(168, -1);
            card.add_css_class("hd-album-card");
            card.set_halign(gtk::Align::Center);
            card.set_valign(gtk::Align::Start);

            let cover = Cover::new(148, "media-optical-symbolic", "hedaya-album");
            cover.widget.set_halign(gtk::Align::Center);

            let title = gtk::Label::new(None);
            title.set_wrap(true);
            title.set_justify(gtk::Justification::Left);
            title.set_xalign(0.0);
            title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            title.set_lines(2);
            title.set_widget_name("title");
            title.add_css_class("hd-card-title");

            let artist_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let dot = widgets::palette_dot("hedaya-album");
            dot.set_widget_name("palette-dot");
            let artist = gtk::Label::new(None);
            artist.add_css_class("hd-card-subtitle");
            artist.set_hexpand(true);
            artist.set_xalign(0.0);
            artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
            artist.set_widget_name("artist");
            artist_row.append(&dot);
            artist_row.append(&artist);

            let count = gtk::Label::new(None);
            count.add_css_class("hd-card-subtitle");
            count.set_xalign(0.0);
            count.set_ellipsize(gtk::pango::EllipsizeMode::End);
            count.set_widget_name("count");
            widgets::apply_numerals(&count);

            card.append(&cover.widget);
            card.append(&title);
            card.append(&artist_row);
            card.append(&count);
            item.set_child(Some(&card));
            item.set_activatable(true);
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let Some(card) = item.child().and_downcast::<gtk::Box>() else {
                return;
            };
            let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            let album = obj.borrow::<AlbumWrap>();
            card.set_widget_name(&format!("pos-{}", item.position()));
            let seed = widgets::album_seed(&album.0.name, &album.0.artist);
            widgets::set_cover_artwork(&card, album.0.artwork_path.as_deref(), Some(&seed), 240);
            if let Some(dot) = widgets::find_named::<gtk::Box>(&card, "palette-dot") {
                widgets::apply_palette_class(&dot, &seed);
            }
            set_card_label(&card, "title", &album.0.name);
            set_card_label(&card, "artist", &album.0.artist);
            let count = count_label(album.0.track_count, "track", "tracks");
            set_card_label(&card, "count", &count);
            card.set_tooltip_text(Some(&format!(
                "{}\n{}\n{}",
                album.0.name, album.0.artist, count
            )));
            widgets::set_accessible(
                &card,
                &widgets::card_accessible_label(&album.0.name, &album.0.artist),
                Some(&count),
            );
        });

        let grid = gtk::GridView::new(Some(selection), Some(factory));
        grid.set_max_columns(8);
        grid.set_min_columns(1);
        grid.add_css_class("hd-album-grid");
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&grid)
            .build();
        let empty = empty_page(
            "media-optical-symbolic",
            "No albums",
            "Albums appear here after Hedaya scans your music folders.",
        );
        let browse_stack = gtk::Stack::new();
        browse_stack.set_vexpand(true);
        browse_stack.add_named(&scrolled, Some("grid"));
        browse_stack.add_named(&empty, Some("empty"));

        let browse_heading = widgets::page_heading("Albums", "Explore your collection by album.");
        let browse = gtk::Box::new(gtk::Orientation::Vertical, 10);
        browse.add_css_class("hd-page");
        browse.set_vexpand(true);
        browse.append(&browse_heading);
        browse.append(&search);
        browse.append(&browse_stack);

        let back = widgets::icon_button("go-previous-symbolic", "Back to albums");
        back.set_valign(gtk::Align::Start);

        let detail_cover = Cover::new(128, "media-optical-symbolic", "hedaya-album");
        detail_cover.widget.set_halign(gtk::Align::Center);
        detail_cover.widget.set_valign(gtk::Align::Center);
        detail_cover.picture.set_widget_name("detail-art");
        detail_cover.icon.set_widget_name("detail-art-fallback");
        detail_cover
            .fallback
            .set_widget_name("detail-art-fallback-box");
        detail_cover.widget.set_widget_name("detail-art-box");
        let detail_art = detail_cover.picture.clone();

        let eyebrow = gtk::Label::new(Some("ALBUM"));
        eyebrow.set_xalign(0.0);
        eyebrow.add_css_class("hd-eyebrow");
        eyebrow.add_css_class("hd-banner-eyebrow");

        let detail_title = gtk::Label::new(Some("Album"));
        detail_title.add_css_class("hd-banner-title");
        detail_title.set_xalign(0.0);
        detail_title.set_wrap(true);
        detail_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        detail_title.set_lines(2);
        detail_title.set_widget_name("album-detail-title");

        let detail_meta = gtk::Label::new(Some(""));
        detail_meta.set_xalign(0.0);
        detail_meta.set_wrap(true);
        detail_meta.add_css_class("hd-banner-meta");

        let play_album = gtk::Button::with_label("Play Album");
        play_album.set_widget_name("play-album");
        play_album.add_css_class("hd-button");
        play_album.add_css_class("suggested-action");
        play_album.add_css_class("hd-primary");
        play_album.set_tooltip_text(Some("Play every track on this album"));
        let queue_album = gtk::Button::with_label("Add Album to Queue");
        queue_album.set_widget_name("queue-album");
        queue_album.add_css_class("hd-button");
        queue_album.set_tooltip_text(Some("Add every track on this album to the queue"));
        let actions = gtk::FlowBox::new();
        actions.add_css_class("hd-action-flow");
        actions.set_selection_mode(gtk::SelectionMode::None);
        actions.set_max_children_per_line(2);
        actions.set_min_children_per_line(1);
        actions.set_column_spacing(8);
        actions.set_row_spacing(6);
        actions.set_halign(gtk::Align::Start);
        actions.append(&play_album);
        actions.append(&queue_album);

        let titles = gtk::Box::new(gtk::Orientation::Vertical, 4);
        titles.set_hexpand(true);
        titles.set_valign(gtk::Align::Center);
        titles.append(&eyebrow);
        titles.append(&detail_title);
        titles.append(&detail_meta);
        titles.append(&actions);

        let banner_row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        banner_row.append(&detail_cover.widget);
        banner_row.append(&titles);

        let banner = gtk::Box::new(gtk::Orientation::Vertical, 10);
        banner.add_css_class("hd-banner");
        banner.add_css_class("hd-gradient");
        banner.add_css_class("hd-pal-4");
        let back_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        back_row.append(&back);
        banner.append(&back_row);
        banner.append(&banner_row);

        let (detail_list, detail_store) = track_list_view(highlight);
        let detail_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&detail_list)
            .build();
        let list_shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list_shell.add_css_class("hd-list-shell");
        list_shell.set_vexpand(true);
        list_shell.append(&detail_scroll);

        let detail = gtk::Box::new(gtk::Orientation::Vertical, 12);
        detail.add_css_class("hd-page");
        detail.set_vexpand(true);
        detail.append(&banner);
        detail.append(&list_shell);

        let widget = gtk::Stack::new();
        widget.set_vexpand(true);
        widget.add_named(&browse, Some("browse"));
        widget.add_named(&detail, Some("detail"));
        widget.set_visible_child_name("browse");

        Self {
            widget,
            grid,
            store,
            search,
            detail_title,
            detail_meta,
            detail_art,
            detail_list,
            detail_store,
            back,
            empty,
            browse_stack,
            banner,
            detail_cover,
        }
    }
}

impl Default for AlbumView {
    fn default() -> Self {
        Self::new(&PlaybackHighlight::new())
    }
}

impl AlbumView {
    pub fn set_albums(&self, albums: &[Album]) {
        self.store.remove_all();
        for album in albums {
            self.store
                .append(&glib::BoxedAnyObject::new(AlbumWrap(album.clone())));
        }
        self.browse_stack
            .set_visible_child_name(if albums.is_empty() { "empty" } else { "grid" });
    }

    pub fn selected_album(&self) -> Option<Album> {
        let selection = self.grid.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let album = boxed.borrow::<AlbumWrap>().0.clone();
        Some(album)
    }

    pub fn album_at(&self, position: u32) -> Option<Album> {
        let model = self.grid.model()?;
        let item = model.item(position)?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let album = boxed.borrow::<AlbumWrap>().0.clone();
        Some(album)
    }

    pub fn show_album(&self, album: &Album, tracks: &[Track]) {
        let seed = widgets::album_seed(&album.name, &album.artist);
        self.detail_title.set_text(&album.name);
        let count = count_label(tracks.len() as i64, "track", "tracks");
        let mut meta = format!("{} · {}", album.artist, count);
        if let Some(year) = album.year.filter(|year| *year > 0) {
            meta.push_str(&format!(" · {year}"));
        }
        self.detail_meta.set_text(&meta);
        widgets::apply_palette_class(&self.banner, &seed);
        self.detail_cover.set_seed(&seed);
        self.detail_cover.set_artwork(album.artwork_path.as_deref());
        widgets::set_accessible(
            &self.banner,
            &format!("Album {} by {}", album.name, album.artist),
            Some(&meta),
        );
        fill_store(&self.detail_store, tracks);
        self.widget.set_visible_child_name("detail");
    }

    pub fn show_browse(&self) {
        self.widget.set_visible_child_name("browse");
    }

    pub fn selected_detail_track(&self) -> Option<Track> {
        selected_tracks(&self.detail_list).into_iter().next()
    }

    pub fn selected_detail_tracks(&self) -> Vec<Track> {
        selected_tracks(&self.detail_list)
    }

    pub fn play_album_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        widgets::find_named(&detail, "play-album")
    }

    pub fn queue_album_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        widgets::find_named(&detail, "queue-album")
    }
}

#[derive(Clone)]
struct AlbumWrap(Album);

fn set_card_label(card: &gtk::Box, name: &str, text: &str) {
    if let Some(label) = widgets::find_named::<gtk::Label>(card, name) {
        label.set_text(text);
    }
}
