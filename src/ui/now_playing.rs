use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::models::Track;
use crate::ui::library_view::track_factory;

#[derive(Clone)]
pub struct QueueView {
    pub widget: gtk::Box,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub clear: gtk::Button,
    pub remove: gtk::Button,
    pub up: gtk::Button,
    pub down: gtk::Button,
    pub shuffle: gtk::Button,
}

impl QueueView {
    pub fn new() -> Self {
        let clear = gtk::Button::with_label("Clear Queue");
        let remove = gtk::Button::with_label("Remove");
        let up = gtk::Button::with_label("Move Up");
        let down = gtk::Button::with_label("Move Down");
        let shuffle = gtk::Button::with_label("Shuffle Queue");

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&shuffle);
        actions.append(&up);
        actions.append(&down);
        actions.append(&remove);
        actions.append(&clear);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        let list = gtk::ListView::new(Some(selection), Some(track_factory()));
        let scrolled = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&list)
            .build();

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
        widget.set_margin_top(8);
        widget.set_margin_bottom(8);
        widget.set_margin_start(8);
        widget.set_margin_end(8);
        widget.append(&actions);
        widget.append(&scrolled);

        Self {
            widget,
            list,
            store,
            clear,
            remove,
            up,
            down,
            shuffle,
        }
    }

    pub fn set_tracks(&self, tracks: &[Track]) {
        self.store.remove_all();
        for track in tracks {
            self.store.append(&glib::BoxedAnyObject::new(track.clone()));
        }
    }

    pub fn selected_index(&self) -> Option<u32> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let selected = selection.selected();
        if selected == gtk::INVALID_LIST_POSITION {
            None
        } else {
            Some(selected)
        }
    }
}
