use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::models::{Album, Track};
use crate::ui::library_view::track_factory;

#[derive(Clone)]
pub struct AlbumView {
    pub widget: gtk::Stack,
    pub grid: gtk::GridView,
    pub store: gio::ListStore,
    pub search: gtk::SearchEntry,
    pub detail_title: gtk::Label,
    pub detail_list: gtk::ListView,
    pub detail_store: gio::ListStore,
    pub back: gtk::Button,
}

impl AlbumView {
    pub fn new() -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search albums"));
        search.set_hexpand(true);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
            card.set_size_request(140, 180);
            let art = gtk::Image::from_icon_name("media-optical-symbolic");
            art.set_pixel_size(120);
            art.set_widget_name("art");
            let title = gtk::Label::new(None);
            title.set_wrap(true);
            title.set_justify(gtk::Justification::Center);
            title.set_widget_name("title");
            let artist = gtk::Label::new(None);
            artist.add_css_class("dim-label");
            artist.set_widget_name("artist");
            card.append(&art);
            card.append(&title);
            card.append(&artist);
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
            if let Some(art) = named::<gtk::Image>(&card, "art") {
                if let Some(path) = &album.0.artwork_path {
                    if std::path::Path::new(path).exists() {
                        art.set_from_file(Some(path));
                    } else {
                        art.set_icon_name(Some("media-optical-symbolic"));
                    }
                } else {
                    art.set_icon_name(Some("media-optical-symbolic"));
                }
            }
            if let Some(title) = named::<gtk::Label>(&card, "title") {
                title.set_text(&album.0.name);
            }
            if let Some(artist) = named::<gtk::Label>(&card, "artist") {
                artist.set_text(&album.0.artist);
            }
        });

        let grid = gtk::GridView::new(Some(selection), Some(factory));
        grid.set_max_columns(8);
        grid.set_min_columns(2);
        let scrolled = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&grid)
            .build();

        let browse = gtk::Box::new(gtk::Orientation::Vertical, 8);
        browse.set_margin_top(8);
        browse.set_margin_bottom(8);
        browse.set_margin_start(8);
        browse.set_margin_end(8);
        browse.append(&search);
        browse.append(&scrolled);

        let back = gtk::Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back to albums"));
        let detail_title = gtk::Label::new(Some("Album"));
        detail_title.add_css_class("title-2");
        detail_title.set_xalign(0.0);
        detail_title.set_hexpand(true);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&back);
        header.append(&detail_title);

        let detail_store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let detail_selection = gtk::SingleSelection::new(Some(detail_store.clone()));
        let detail_list = gtk::ListView::new(Some(detail_selection), Some(track_factory()));
        let detail_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&detail_list)
            .build();
        let play_album = gtk::Button::with_label("Play Album");
        play_album.set_widget_name("play-album");
        play_album.add_css_class("suggested-action");

        let detail = gtk::Box::new(gtk::Orientation::Vertical, 8);
        detail.set_margin_top(8);
        detail.set_margin_bottom(8);
        detail.set_margin_start(8);
        detail.set_margin_end(8);
        detail.append(&header);
        detail.append(&play_album);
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
            detail_list,
            detail_store,
            back,
        }
    }

    pub fn set_albums(&self, albums: &[Album]) {
        self.store.remove_all();
        for album in albums {
            self.store
                .append(&glib::BoxedAnyObject::new(AlbumWrap(album.clone())));
        }
    }

    pub fn selected_album(&self) -> Option<Album> {
        let selection = self.grid.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let album = boxed.borrow::<AlbumWrap>().0.clone();
        Some(album)
    }

    pub fn show_album(&self, album: &Album, tracks: &[Track]) {
        self.detail_title
            .set_text(&format!("{} — {}", album.name, album.artist));
        self.detail_store.remove_all();
        for track in tracks {
            self.detail_store
                .append(&glib::BoxedAnyObject::new(track.clone()));
        }
        self.widget.set_visible_child_name("detail");
    }

    pub fn show_browse(&self) {
        self.widget.set_visible_child_name("browse");
    }

    pub fn selected_detail_track(&self) -> Option<Track> {
        let selection = self
            .detail_list
            .model()?
            .downcast::<gtk::SingleSelection>()
            .ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let track = boxed.borrow::<Track>().clone();
        Some(track)
    }

    pub fn play_album_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        find_button(&detail, "play-album")
    }
}

#[derive(Clone)]
struct AlbumWrap(Album);

fn named<T: IsA<gtk::Widget> + glib::types::StaticType>(
    container: &gtk::Box,
    name: &str,
) -> Option<T> {
    let mut child = container.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            return widget.downcast::<T>().ok();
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
