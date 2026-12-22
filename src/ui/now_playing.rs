use gtk::gio;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::Track;
use crate::ui::library_view::{empty_page, fill_store, track_list_view};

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
    pub empty: adw::StatusPage,
    pub stack: gtk::Stack,
    pub status: gtk::Label,
}

impl QueueView {
    pub fn new() -> Self {
        let clear = gtk::Button::with_label("Clear Queue");
        clear.set_tooltip_text(Some("Remove every track from the queue"));
        let remove = gtk::Button::with_label("Remove");
        remove.set_tooltip_text(Some("Remove the selected queue entries"));
        let up = gtk::Button::with_label("Move Up");
        let down = gtk::Button::with_label("Move Down");
        let shuffle = gtk::Button::with_label("Shuffle Queue");
        shuffle.set_tooltip_text(Some("Toggle shuffle"));

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&shuffle);
        actions.append(&up);
        actions.append(&down);
        actions.append(&remove);
        actions.append(&clear);

        let status = gtk::Label::new(Some("Queue is empty"));
        status.set_xalign(0.0);
        status.add_css_class("dim-label");

        let (list, store) = track_list_view();
        let scrolled = gtk::ScrolledWindow::builder()
            .vexpand(true)
            .child(&list)
            .build();
        let empty = empty_page(
            "media-playlist-consecutive-symbolic",
            "Queue is empty",
            "Play a track, or add tracks from the library. You can also drag tracks into the queue.",
        );
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&scrolled, Some("list"));
        stack.add_named(&empty, Some("empty"));

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.set_margin_top(12);
        widget.set_margin_bottom(12);
        widget.set_margin_start(12);
        widget.set_margin_end(12);
        widget.append(&actions);
        widget.append(&status);
        widget.append(&stack);

        Self {
            widget,
            list,
            store,
            clear,
            remove,
            up,
            down,
            shuffle,
            empty,
            stack,
            status,
        }
    }

    pub fn set_tracks(&self, tracks: &[Track]) {
        fill_store(&self.store, tracks);
        if tracks.is_empty() {
            self.status.set_text("Queue is empty");
            self.stack.set_visible_child_name("empty");
        } else {
            self.status.set_text(&format!(
                "{} in queue",
                crate::utils::text::count_label(tracks.len() as i64, "track", "tracks")
            ));
            self.stack.set_visible_child_name("list");
        }
    }

    pub fn selected_index(&self) -> Option<u32> {
        self.selected_indices().into_iter().next()
    }

    pub fn selected_indices(&self) -> Vec<u32> {
        let Some(model) = self.list.model() else {
            return Vec::new();
        };
        let mut indices = Vec::new();
        for index in 0..model.n_items() {
            if model.is_selected(index) {
                indices.push(index);
            }
        }
        indices
    }
}

impl Default for QueueView {
    fn default() -> Self {
        Self::new()
    }
}
