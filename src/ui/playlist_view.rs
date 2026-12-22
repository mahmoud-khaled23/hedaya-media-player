use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::models::{Playlist, Track};
use crate::ui::library_view::track_factory;

#[derive(Clone)]
struct PlaylistWrap(Playlist);

#[derive(Clone)]
pub struct PlaylistView {
    pub widget: gtk::Stack,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub new_button: gtk::Button,
    pub detail_title: gtk::Label,
    pub detail_list: gtk::ListView,
    pub detail_store: gio::ListStore,
    pub back: gtk::Button,
    pub play_button: gtk::Button,
    pub rename_button: gtk::Button,
    pub delete_button: gtk::Button,
    pub add_queue_button: gtk::Button,
}

impl PlaylistView {
    pub fn new() -> Self {
        let new_button = gtk::Button::with_label("New Playlist");
        new_button.add_css_class("suggested-action");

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
            let playlist = obj.borrow::<PlaylistWrap>();
            if let Some(name) = child_named::<gtk::Label>(&row, "name") {
                name.set_text(&playlist.0.name);
            }
            if let Some(meta) = child_named::<gtk::Label>(&row, "meta") {
                meta.set_text(&format!("{} tracks", playlist.0.track_count));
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
        browse.append(&new_button);
        browse.append(&scrolled);

        let back = gtk::Button::from_icon_name("go-previous-symbolic");
        let detail_title = gtk::Label::new(Some("Playlist"));
        detail_title.add_css_class("title-2");
        detail_title.set_hexpand(true);
        detail_title.set_xalign(0.0);
        let play_button = gtk::Button::with_label("Play");
        play_button.add_css_class("suggested-action");
        let add_queue_button = gtk::Button::with_label("Add to Queue");
        let rename_button = gtk::Button::with_label("Rename");
        let delete_button = gtk::Button::with_label("Delete");
        delete_button.add_css_class("destructive-action");

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&back);
        header.append(&detail_title);
        header.append(&play_button);
        header.append(&add_queue_button);
        header.append(&rename_button);
        header.append(&delete_button);

        let detail_store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let detail_selection = gtk::SingleSelection::new(Some(detail_store.clone()));
        let detail_list = gtk::ListView::new(Some(detail_selection), Some(track_factory()));
        let detail_scroll = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&detail_list)
            .build();

        let move_up = gtk::Button::with_label("Move Up");
        move_up.set_widget_name("move-up");
        let move_down = gtk::Button::with_label("Move Down");
        move_down.set_widget_name("move-down");
        let remove = gtk::Button::with_label("Remove from Playlist");
        remove.set_widget_name("remove-track");
        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&move_up);
        actions.append(&move_down);
        actions.append(&remove);

        let detail = gtk::Box::new(gtk::Orientation::Vertical, 8);
        detail.set_margin_top(8);
        detail.set_margin_bottom(8);
        detail.set_margin_start(8);
        detail.set_margin_end(8);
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
            new_button,
            detail_title,
            detail_list,
            detail_store,
            back,
            play_button,
            rename_button,
            delete_button,
            add_queue_button,
        }
    }

    pub fn set_playlists(&self, playlists: &[Playlist]) {
        self.store.remove_all();
        for playlist in playlists {
            self.store
                .append(&glib::BoxedAnyObject::new(PlaylistWrap(playlist.clone())));
        }
    }

    pub fn selected_playlist(&self) -> Option<Playlist> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let playlist = boxed.borrow::<PlaylistWrap>().0.clone();
        Some(playlist)
    }

    pub fn show_playlist(&self, playlist: &Playlist, tracks: &[Track]) {
        self.detail_title.set_text(&playlist.name);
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

    pub fn action_button(&self, name: &str) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        find_button(&detail, name)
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
