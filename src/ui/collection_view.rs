use gtk::gio;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::Track;
use crate::ui::library_view::{
    action_button, empty_page, fill_store, selected_tracks, track_list_view,
};

#[derive(Clone)]
pub struct CollectionView {
    pub widget: gtk::Box,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub status: gtk::Label,
    pub empty: adw::StatusPage,
    pub stack: gtk::Stack,
    pub play_btn: gtk::Button,
    pub queue_btn: gtk::Button,
    pub extra_btn: gtk::Button,
    pub limit: gtk::DropDown,
    pub limit_box: gtk::Box,
}

impl CollectionView {
    pub fn new(
        empty_icon: &str,
        empty_title: &str,
        empty_description: &str,
        play_label: &str,
        queue_label: &str,
        extra_label: &str,
        show_limit: bool,
    ) -> Self {
        let status = gtk::Label::new(Some(""));
        status.set_xalign(0.0);
        status.add_css_class("dim-label");
        status.set_hexpand(true);

        let limit = gtk::DropDown::from_strings(&["25", "50", "100", "250", "500"]);
        limit.set_selected(2);
        limit.set_tooltip_text(Some("How many tracks to show"));
        let limit_label = gtk::Label::new(Some("Show"));
        limit_label.add_css_class("dim-label");
        let limit_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        limit_box.append(&limit_label);
        limit_box.append(&limit);
        limit_box.set_visible(show_limit);

        let play_btn = action_button(play_label, play_label);
        play_btn.add_css_class("suggested-action");
        let queue_btn = action_button(queue_label, queue_label);
        let extra_btn = action_button(extra_label, extra_label);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&status);
        header.append(&limit_box);
        header.append(&play_btn);
        header.append(&queue_btn);
        header.append(&extra_btn);

        let (list, store) = track_list_view();
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let empty = empty_page(empty_icon, empty_title, empty_description);
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&scrolled, Some("list"));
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
            list,
            store,
            status,
            empty,
            stack,
            play_btn,
            queue_btn,
            extra_btn,
            limit,
            limit_box,
        }
    }

    pub fn set_tracks(&self, tracks: &[Track], empty_status: &str) {
        fill_store(&self.store, tracks);
        if tracks.is_empty() {
            self.status.set_text(empty_status);
            self.stack.set_visible_child_name("empty");
        } else {
            self.status.set_text(&crate::utils::text::count_label(
                tracks.len() as i64,
                "track",
                "tracks",
            ));
            self.stack.set_visible_child_name("list");
        }
    }

    pub fn selected_tracks(&self) -> Vec<Track> {
        selected_tracks(&self.list)
    }

    pub fn limit_value(&self) -> i64 {
        match self.limit.selected() {
            0 => 25,
            1 => 50,
            3 => 250,
            4 => 500,
            _ => 100,
        }
    }

    pub fn set_limit_value(&self, limit: i64) {
        let selected = match limit {
            25 => 0,
            50 => 1,
            250 => 3,
            500 => 4,
            _ => 2,
        };
        self.limit.set_selected(selected);
    }
}
