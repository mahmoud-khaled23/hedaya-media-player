use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::models::{Artist, Track};
use crate::ui::library_view::{empty_page, fill_store, selected_tracks, track_list_view};

#[derive(Clone)]
struct ArtistWrap(Artist);

#[derive(Clone)]
pub struct ArtistView {
    pub widget: gtk::Stack,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub search: gtk::SearchEntry,
    pub detail_title: gtk::Label,
    pub detail_meta: gtk::Label,
    pub detail_list: gtk::ListView,
    pub detail_store: gio::ListStore,
    pub back: gtk::Button,
    pub browse_stack: gtk::Stack,
}

impl ArtistView {
    pub fn new() -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Filter artists"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Filter artists by name"));

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            row.set_margin_top(8);
            row.set_margin_bottom(8);
            row.set_margin_start(8);
            row.set_margin_end(8);
            let art = gtk::Picture::new();
            art.set_size_request(40, 40);
            art.set_content_fit(gtk::ContentFit::Cover);
            art.add_css_class("artwork");
            art.set_widget_name("art");
            let fallback = gtk::Image::from_icon_name("avatar-default-symbolic");
            fallback.set_pixel_size(28);
            fallback.set_widget_name("art-fallback");
            let art_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            art_box.set_size_request(40, 40);
            art_box.append(&art);
            art_box.append(&fallback);
            art_box.set_widget_name("art-box");
            let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
            text.set_hexpand(true);
            let name = gtk::Label::new(None);
            name.set_xalign(0.0);
            name.set_widget_name("name");
            name.add_css_class("heading");
            let meta = gtk::Label::new(None);
            meta.set_xalign(0.0);
            meta.add_css_class("dim-label");
            meta.set_widget_name("meta");
            text.append(&name);
            text.append(&meta);
            row.append(&art_box);
            row.append(&text);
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
            row.set_widget_name(&format!("pos-{}", item.position()));
            bind_artist_art(&row, artist.0.artwork_path.as_deref());
            if let Some(name) = child_named::<gtk::Label>(&row, "name") {
                name.set_text(&artist.0.name);
            }
            if let Some(meta) = child_named::<gtk::Label>(&row, "meta") {
                meta.set_text(&format!(
                    "{} · {}",
                    crate::utils::text::count_label(artist.0.album_count, "album", "albums"),
                    crate::utils::text::count_label(artist.0.track_count, "track", "tracks")
                ));
            }
        });
        let list = gtk::ListView::new(Some(selection), Some(factory));
        list.add_css_class("boxed-list");
        let scrolled = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&list)
            .build();
        let empty = empty_page(
            "avatar-default-symbolic",
            "No artists",
            "Artists appear here after Hedaya scans your music folders.",
        );
        let browse_stack = gtk::Stack::new();
        browse_stack.set_vexpand(true);
        browse_stack.add_named(&scrolled, Some("list"));
        browse_stack.add_named(&empty, Some("empty"));

        let browse = gtk::Box::new(gtk::Orientation::Vertical, 10);
        browse.set_margin_top(12);
        browse.set_margin_bottom(12);
        browse.set_margin_start(12);
        browse.set_margin_end(12);
        browse.append(&search);
        browse.append(&browse_stack);

        let back = gtk::Button::from_icon_name("go-previous-symbolic");
        back.set_tooltip_text(Some("Back to artists"));
        let detail_title = gtk::Label::new(Some("Artist"));
        detail_title.add_css_class("title-2");
        detail_title.set_xalign(0.0);
        detail_title.set_hexpand(true);
        let detail_meta = gtk::Label::new(Some(""));
        detail_meta.set_xalign(0.0);
        detail_meta.add_css_class("dim-label");
        let titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
        titles.set_hexpand(true);
        titles.append(&detail_title);
        titles.append(&detail_meta);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&back);
        header.append(&titles);
        let play = gtk::Button::with_label("Play Artist");
        play.set_widget_name("play-artist");
        play.add_css_class("suggested-action");
        let queue = gtk::Button::with_label("Add Artist to Queue");
        queue.set_widget_name("queue-artist");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&play);
        actions.append(&queue);

        let (detail_list, detail_store) = track_list_view();
        let detail_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&detail_list)
            .build();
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

        Self {
            widget,
            list,
            store,
            search,
            detail_title,
            detail_meta,
            detail_list,
            detail_store,
            back,
            browse_stack,
        }
    }

    pub fn set_artists(&self, artists: &[Artist]) {
        self.store.remove_all();
        for artist in artists {
            self.store
                .append(&glib::BoxedAnyObject::new(ArtistWrap(artist.clone())));
        }
        self.browse_stack
            .set_visible_child_name(if artists.is_empty() { "empty" } else { "list" });
    }

    pub fn selected_artist(&self) -> Option<Artist> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let artist = boxed.borrow::<ArtistWrap>().0.clone();
        Some(artist)
    }

    pub fn artist_at(&self, position: u32) -> Option<Artist> {
        let model = self.list.model()?;
        let item = model.item(position)?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let artist = boxed.borrow::<ArtistWrap>().0.clone();
        Some(artist)
    }

    pub fn show_artist(&self, artist: &Artist, tracks: &[Track]) {
        self.detail_title.set_text(&artist.name);
        self.detail_meta.set_text(&format!(
            "{} · {}",
            crate::utils::text::count_label(artist.album_count, "album", "albums"),
            crate::utils::text::count_label(artist.track_count, "track", "tracks")
        ));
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

    pub fn play_artist_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        find_button(&detail, "play-artist")
    }

    pub fn queue_artist_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        find_button(&detail, "queue-artist")
    }
}

impl Default for ArtistView {
    fn default() -> Self {
        Self::new()
    }
}

fn bind_artist_art(row: &gtk::Box, path: Option<&str>) {
    let art = child_named::<gtk::Picture>(row, "art");
    let fallback = child_named::<gtk::Image>(row, "art-fallback");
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

fn child_named<T: IsA<gtk::Widget> + glib::types::StaticType>(
    container: &gtk::Box,
    name: &str,
) -> Option<T> {
    let mut child = container.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            return widget.downcast::<T>().ok();
        }
        if let Some(inner) = widget.downcast_ref::<gtk::Box>() {
            if let Some(found) = child_named::<T>(inner, name) {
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
