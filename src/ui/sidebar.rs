use gtk::prelude::*;
use libadwaita as adw;

#[derive(Clone)]
pub struct Sidebar {
    pub widget: gtk::Box,
    pub list: gtk::ListBox,
}

impl Sidebar {
    pub fn new() -> Self {
        let list = gtk::ListBox::new();
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.add_css_class("navigation-sidebar");
        list.set_vexpand(true);

        for (id, label, icon) in [
            ("library", "Library", "audio-x-generic-symbolic"),
            ("favorites", "Favorites", "starred-symbolic"),
            ("recent", "Recently Played", "document-open-recent-symbolic"),
            ("added", "Recently Added", "list-add-symbolic"),
            ("albums", "Albums", "media-optical-symbolic"),
            ("artists", "Artists", "avatar-default-symbolic"),
            ("playlists", "Playlists", "view-list-symbolic"),
            ("queue", "Queue", "media-playlist-consecutive-symbolic"),
            ("folders", "Folders", "folder-symbolic"),
        ] {
            let row = gtk::ListBoxRow::new();
            row.set_widget_name(id);
            let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            box_.set_margin_top(8);
            box_.set_margin_bottom(8);
            box_.set_margin_start(12);
            box_.set_margin_end(12);
            let image = gtk::Image::from_icon_name(icon);
            let text = gtk::Label::new(Some(label));
            text.set_xalign(0.0);
            text.set_hexpand(true);
            box_.append(&image);
            box_.append(&text);
            row.set_child(Some(&box_));
            row.set_tooltip_text(Some(label));
            list.append(&row);
        }

        if let Some(first) = list.row_at_index(0) {
            list.select_row(Some(&first));
        }

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.append(&list);

        Self { widget, list }
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self::new()
    }
}

impl Sidebar {
    pub fn selected_id(&self) -> String {
        self.list
            .selected_row()
            .map(|row| row.widget_name().to_string())
            .unwrap_or_else(|| "library".into())
    }

    pub fn select(&self, id: &str) {
        let mut index = 0;
        while let Some(row) = self.list.row_at_index(index) {
            if row.widget_name() == id {
                self.list.select_row(Some(&row));
                return;
            }
            index += 1;
        }
    }
}

pub fn wrap_sidebar(sidebar: &Sidebar) -> adw::ToolbarView {
    let toolbar = adw::ToolbarView::new();
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(false);
    header.set_title_widget(Some(&adw::WindowTitle::new("Hedaya", "")));
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&sidebar.widget));
    toolbar
}
