use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::models::{Artist, Track};
use crate::ui::library_view::track_factory;

#[derive(Clone)]
struct ArtistWrap(Artist);

#[derive(Clone)]
pub struct ArtistView {
    pub widget: gtk::Stack,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub search: gtk::SearchEntry,
    pub detail_title: gtk::Label,
    pub detail_list: gtk::ListView,
    pub detail_store: gio::ListStore,
    pub back: gtk::Button,
}

impl ArtistView {
    pub fn new() -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search artists"));
        search.set_hexpand(true);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let row = gtk::Box::new(gtk::Orientation::Vertical, 2);
            row.set_margin_top(8);
            row.set_margin_bottom(8);
            row.set_margin_start(8);
            row.set_margin_end(8);
            let name = gtk::Label::new(None);
            name.set_xalign(0.0);
            name.set_widget_name("name");
            let meta = gtk::Label::new(None);
            meta.set_xalign(0.0);
            meta.add_css_class("dim-label");
            meta.set_widget_name("meta");
            row.append(&name);
            row.append(&meta);
            item.set_child(Some(&row));
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let Some(row) = item.child().and_downcast::<gtk::Box>() else {
                return;
            };
            let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            let artist = obj.borrow::<ArtistWrap>();
            if let Some(name) = child_named::<gtk::Label>(&row, "name") {
                name.set_text(&artist.0.name);
            }
            if let Some(meta) = child_named::<gtk::Label>(&row, "meta") {
                meta.set_text(&format!(
                    "{} albums · {} tracks",
                    artist.0.album_count, artist.0.track_count
                ));
            }
        });
        let list = gtk::ListView::new(Some(selection), Some(factory));
        let scrolled = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&list)
            .build();
        let browse = gtk::Box::new(gtk::Orientation::Vertical, 8);
        browse.set_margin_top(8);
        browse.set_margin_bottom(8);
        browse.set_margin_start(8);
        browse.set_margin_end(8);
        browse.append(&search);
        browse.append(&scrolled);

        let back = gtk::Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back to artists"));
        let detail_title = gtk::Label::new(Some("Artist"));
        detail_title.add_css_class("title-2");
        detail_title.set_xalign(0.0);
        detail_title.set_hexpand(true);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&back);
        header.append(&detail_title);
        let play = gtk::Button::with_label("Play Artist");
        play.set_widget_name("play-artist");
        play.add_css_class("suggested-action");

        let detail_store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let detail_selection = gtk::SingleSelection::new(Some(detail_store.clone()));
        let detail_list = gtk::ListView::new(Some(detail_selection), Some(track_factory()));
        let detail_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&detail_list)
            .build();
        let detail = gtk::Box::new(gtk::Orientation::Vertical, 8);
        detail.set_margin_top(8);
        detail.set_margin_bottom(8);
        detail.set_margin_start(8);
        detail.set_margin_end(8);
        detail.append(&header);
        detail.append(&play);
        detail.append(&detail_scroll);

        let widget = gtk::Stack::new();
        widget.add_named(&browse, Some("browse"));
        widget.add_named(&detail, Some("detail"));

        Self {
            widget,
            list,
            store,
            search,
            detail_title,
            detail_list,
            detail_store,
            back,
        }
    }

    pub fn set_artists(&self, artists: &[Artist]) {
        self.store.remove_all();
        for artist in artists {
            self.store
                .append(&glib::BoxedAnyObject::new(ArtistWrap(artist.clone())));
        }
    }

    pub fn selected_artist(&self) -> Option<Artist> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let artist = boxed.borrow::<ArtistWrap>().0.clone();
        Some(artist)
    }

    pub fn show_artist(&self, artist: &Artist, tracks: &[Track]) {
        self.detail_title.set_text(&artist.name);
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

    pub fn play_artist_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        find_button(&detail, "play-artist")
    }
}

fn child_named<T: IsA<gtk::Widget> + glib::types::StaticType>(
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
