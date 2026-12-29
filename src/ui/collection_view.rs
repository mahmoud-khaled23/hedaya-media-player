use gtk::gio;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::Track;
use crate::ui::library_view::{
    action_button, empty_page, fill_store, selected_tracks, track_list_view,
};
use crate::ui::playback_highlight::PlaybackHighlight;
use crate::ui::widgets;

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
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        empty_icon: &str,
        empty_title: &str,
        empty_description: &str,
        play_label: &str,
        queue_label: &str,
        extra_label: &str,
        show_limit: bool,
        highlight: &PlaybackHighlight,
    ) -> Self {
        let status = gtk::Label::new(Some(""));
        status.set_xalign(0.0);
        status.add_css_class("hd-status");
        status.add_css_class("hd-caption");
        status.set_hexpand(true);
        widgets::apply_numerals(&status);

        let limit = gtk::DropDown::from_strings(&["25", "50", "100", "250", "500"]);
        limit.set_selected(2);
        limit.set_tooltip_text(Some("How many tracks to show"));
        let limit_label = gtk::Label::new(Some("Show"));
        limit_label.add_css_class("dim-label");
        limit_label.add_css_class("hd-caption");
        let limit_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        limit_box.set_valign(gtk::Align::Center);
        limit_box.append(&limit_label);
        limit_box.append(&limit);
        limit_box.set_visible(show_limit);

        let play_btn = action_button(play_label, play_label);
        play_btn.add_css_class("suggested-action");
        play_btn.add_css_class("hd-primary");
        let queue_btn = action_button(queue_label, queue_label);
        let extra_btn = action_button(extra_label, extra_label);

        let actions = gtk::FlowBox::new();
        actions.add_css_class("hd-action-flow");
        actions.set_selection_mode(gtk::SelectionMode::None);
        actions.set_max_children_per_line(4);
        actions.set_min_children_per_line(1);
        actions.set_column_spacing(8);
        actions.set_row_spacing(6);
        actions.set_halign(gtk::Align::Start);
        actions.append(&play_btn);
        actions.append(&queue_btn);
        actions.append(&extra_btn);

        let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        header.append(&status);
        header.append(&limit_box);

        let (list, store) = track_list_view(highlight);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        shell.add_css_class("hd-list-shell");
        shell.set_vexpand(true);
        shell.append(&scrolled);

        let empty = empty_page(empty_icon, empty_title, empty_description);
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&shell, Some("list"));
        stack.add_named(&empty, Some("empty"));

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("hd-page");
        widget.set_vexpand(true);
        widget.append(&header);
        widget.append(&actions);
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

    pub fn add_heading(&self, title: &str, subtitle: &str) {
        let heading = widgets::page_heading(title, subtitle);
        self.widget.prepend(&heading);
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
