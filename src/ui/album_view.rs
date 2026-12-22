use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::{Album, Track};
use crate::ui::library_view::{empty_page, fill_store, selected_tracks, track_list_view};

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
}

impl AlbumView {
    pub fn new() -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Filter albums"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Filter albums by name or artist"));

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
            card.set_size_request(148, 210);
            card.add_css_class("album-card");
            card.set_margin_top(6);
            card.set_margin_bottom(6);
            card.set_margin_start(6);
            card.set_margin_end(6);

            let art = gtk::Picture::new();
            art.set_size_request(128, 128);
            art.set_content_fit(gtk::ContentFit::Cover);
            art.set_can_shrink(true);
            art.add_css_class("artwork");
            art.set_widget_name("art");
            let fallback = gtk::Image::from_icon_name("media-optical-symbolic");
            fallback.set_pixel_size(64);
            fallback.set_widget_name("art-fallback");
            fallback.set_halign(gtk::Align::Center);
            let art_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
            art_box.set_size_request(128, 128);
            art_box.set_halign(gtk::Align::Center);
            art_box.append(&art);
            art_box.append(&fallback);
            art_box.set_widget_name("art-box");

            let title = gtk::Label::new(None);
            title.set_wrap(true);
            title.set_justify(gtk::Justification::Center);
            title.set_ellipsize(gtk::pango::EllipsizeMode::End);
            title.set_lines(2);
            title.set_widget_name("title");
            title.add_css_class("heading");
            let artist = gtk::Label::new(None);
            artist.add_css_class("dim-label");
            artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
            artist.set_widget_name("artist");
            let count = gtk::Label::new(None);
            count.add_css_class("dim-label");
            count.set_widget_name("count");
            card.append(&art_box);
            card.append(&title);
            card.append(&artist);
            card.append(&count);
            item.set_child(Some(&card));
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
            bind_card_art(
                &card,
                album.0.artwork_path.as_deref(),
                "media-optical-symbolic",
            );
            set_card_label(&card, "title", &album.0.name);
            set_card_label(&card, "artist", &album.0.artist);
            let count = if album.0.track_count == 1 {
                "1 track".to_string()
            } else {
                format!("{} tracks", album.0.track_count)
            };
            set_card_label(&card, "count", &count);
            card.set_tooltip_text(Some(&format!(
                "{}\n{}\n{}",
                album.0.name, album.0.artist, count
            )));
        });

        let grid = gtk::GridView::new(Some(selection), Some(factory));
        grid.set_max_columns(8);
        grid.set_min_columns(2);
        let scrolled = gtk::ScrolledWindow::builder()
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

        let browse = gtk::Box::new(gtk::Orientation::Vertical, 10);
        browse.set_margin_top(12);
        browse.set_margin_bottom(12);
        browse.set_margin_start(12);
        browse.set_margin_end(12);
        browse.append(&search);
        browse.append(&browse_stack);

        let back = gtk::Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back to albums"));
        let detail_art = gtk::Picture::new();
        detail_art.set_size_request(72, 72);
        detail_art.set_content_fit(gtk::ContentFit::Cover);
        detail_art.add_css_class("artwork");
        detail_art.set_widget_name("detail-art");
        let detail_fallback = gtk::Image::from_icon_name("media-optical-symbolic");
        detail_fallback.set_pixel_size(48);
        detail_fallback.set_widget_name("detail-art-fallback");
        let detail_art_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        detail_art_box.set_size_request(72, 72);
        detail_art_box.set_halign(gtk::Align::Center);
        detail_art_box.set_valign(gtk::Align::Center);
        detail_art_box.append(&detail_art);
        detail_art_box.append(&detail_fallback);
        let detail_title = gtk::Label::new(Some("Album"));
        detail_title.add_css_class("title-2");
        detail_title.set_xalign(0.0);
        detail_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        let detail_meta = gtk::Label::new(Some(""));
        detail_meta.set_xalign(0.0);
        detail_meta.add_css_class("dim-label");
        let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
        titles.set_hexpand(true);
        titles.append(&detail_title);
        titles.append(&detail_meta);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        header.append(&back);
        header.append(&detail_art_box);
        header.append(&titles);

        let (detail_list, detail_store) = track_list_view();
        let detail_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&detail_list)
            .build();
        let play_album = gtk::Button::with_label("Play Album");
        play_album.set_widget_name("play-album");
        play_album.add_css_class("suggested-action");
        play_album.set_tooltip_text(Some("Play every track on this album"));
        let queue_album = gtk::Button::with_label("Add Album to Queue");
        queue_album.set_widget_name("queue-album");
        queue_album.set_tooltip_text(Some("Add every track on this album to the queue"));
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&play_album);
        actions.append(&queue_album);

        let detail = gtk::Box::new(gtk::Orientation::Vertical, 10);
        detail.set_margin_top(12);
        detail.set_margin_bottom(12);
        detail.set_margin_start(12);
        detail.set_margin_end(12);
        detail.append(&header);
        detail.append(&actions);
        detail.append(&detail_scroll);

        let widget = gtk::Stack::new();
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
        }
    }
}

impl Default for AlbumView {
    fn default() -> Self {
        Self::new()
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
        self.detail_title.set_text(&album.name);
        let count = if tracks.len() == 1 {
            "1 track".to_string()
        } else {
            format!("{} tracks", tracks.len())
        };
        self.detail_meta
            .set_text(&format!("{} · {}", album.artist, count));
        let artwork = album
            .artwork_path
            .as_deref()
            .filter(|path| std::path::Path::new(path).exists());
        if let Some(path) = artwork {
            self.detail_art.set_filename(Some(path));
            self.detail_art.set_visible(true);
        } else {
            self.detail_art.set_filename(None::<&str>);
            self.detail_art.set_visible(false);
        }
        if let Some(parent) = self.detail_art.parent() {
            let mut child = parent.first_child();
            while let Some(widget) = child {
                if widget.widget_name() == "detail-art-fallback" {
                    widget.set_visible(artwork.is_none());
                    break;
                }
                child = widget.next_sibling();
            }
        }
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
        find_button(&detail, "play-album")
    }

    pub fn queue_album_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        find_button(&detail, "queue-album")
    }
}

#[derive(Clone)]
struct AlbumWrap(Album);

fn bind_card_art(card: &gtk::Box, path: Option<&str>, _fallback: &str) {
    let art = find_named::<gtk::Picture>(card, "art");
    let fallback = find_named::<gtk::Image>(card, "art-fallback");
    let exists = path
        .map(|path| std::path::Path::new(path).exists())
        .unwrap_or(false);
    if exists {
        if let (Some(art), Some(path)) = (art, path) {
            art.set_filename(Some(path));
            art.set_visible(true);
        }
        if let Some(fallback) = fallback {
            fallback.set_visible(false);
        }
    } else {
        if let Some(art) = art {
            art.set_visible(false);
        }
        if let Some(fallback) = fallback {
            fallback.set_visible(true);
        }
    }
}

fn set_card_label(card: &gtk::Box, name: &str, text: &str) {
    if let Some(label) = find_named::<gtk::Label>(card, name) {
        label.set_text(text);
    }
}

fn find_named<T: IsA<gtk::Widget> + glib::types::StaticType>(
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

fn find_button(widget: &gtk::Widget, name: &str) -> Option<gtk::Button> {
    if widget.widget_name() == name {
        return widget.clone().downcast::<gtk::Button>().ok();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_button(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
