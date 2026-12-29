use std::cell::Cell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::ui::theme::ThemePreference;
use crate::ui::widgets;

const NAV_ITEMS: [(&str, &str, &str); 7] = [
    ("library", "Discover", "view-grid-symbolic"),
    ("albums", "Albums", "media-optical-symbolic"),
    ("artists", "Artists", "avatar-default-symbolic"),
    (
        "playlists",
        "Playlists",
        "media-playlist-consecutive-symbolic",
    ),
    ("favorites", "Favorites", "starred-symbolic"),
    ("search", "Search", "system-search-symbolic"),
    ("folders", "Folders", "folder-symbolic"),
];

#[derive(Clone)]
pub struct Sidebar {
    pub widget: gtk::Box,
    pub list: gtk::ListBox,
    pub brand: gtk::Box,
    pub theme_button: gtk::Button,
    pub queue_button: gtk::Button,
    pub queue_badge: gtk::Label,
    syncing: Rc<Cell<bool>>,
    queue_active: Rc<Cell<bool>>,
}

impl Sidebar {
    pub fn new() -> Self {
        let brand_mark = gtk::Box::new(gtk::Orientation::Vertical, 0);
        brand_mark.add_css_class("hd-brand-mark");
        brand_mark.set_halign(gtk::Align::Center);
        brand_mark.set_valign(gtk::Align::Center);
        let brand_letter = gtk::Label::new(Some("H"));
        brand_letter.add_css_class("hd-brand-letter");
        brand_letter.set_halign(gtk::Align::Center);
        brand_letter.set_valign(gtk::Align::Center);
        brand_mark.append(&brand_letter);

        let brand = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        brand.add_css_class("hd-dock-brand");
        brand.set_halign(gtk::Align::Center);
        brand.append(&brand_mark);
        brand.set_tooltip_text(Some("Hedaya — native music player"));
        widgets::set_accessible(&brand, "Hedaya", Some("Native music player"));

        let list = gtk::ListBox::new();
        list.add_css_class("hd-dock-list");
        list.set_selection_mode(gtk::SelectionMode::Single);
        list.set_activate_on_single_click(true);
        list.set_vexpand(true);

        for (id, label, icon_name) in NAV_ITEMS {
            let row = gtk::ListBoxRow::new();
            row.set_widget_name(id);
            row.set_tooltip_text(Some(label));
            row.set_activatable(true);

            let content = gtk::Box::new(gtk::Orientation::Vertical, 3);
            content.add_css_class("hd-nav-row");
            content.set_halign(gtk::Align::Center);
            content.set_valign(gtk::Align::Center);
            content.set_can_target(false);

            let icon = gtk::Image::from_icon_name(icon_name);
            icon.set_pixel_size(20);
            icon.add_css_class("hd-nav-icon");
            icon.set_halign(gtk::Align::Center);
            icon.set_can_target(false);

            let text = gtk::Label::new(Some(label));
            text.add_css_class("hd-nav-label");
            text.set_halign(gtk::Align::Center);
            text.set_can_target(false);

            content.append(&icon);
            content.append(&text);
            row.set_child(Some(&content));
            widgets::set_accessible(&row, label, None);
            list.append(&row);
        }

        let theme_button = gtk::Button::from_icon_name(ThemePreference::System.icon_name());
        theme_button.add_css_class("hd-dock-action");
        theme_button.set_tooltip_text(Some("System theme — click to change"));
        theme_button.set_widget_name("theme-button");
        widgets::set_accessible(
            &theme_button,
            "Change theme",
            Some("Cycles between system, light, and dark appearance"),
        );

        let queue_button = gtk::Button::from_icon_name("media-playlist-consecutive-symbolic");
        queue_button.add_css_class("hd-dock-action");
        queue_button.set_tooltip_text(Some("Open queue"));
        queue_button.set_widget_name("queue-button");
        widgets::set_accessible(&queue_button, "Queue", Some("Open the play queue"));

        let queue_badge = gtk::Label::new(Some("0"));
        queue_badge.add_css_class("hd-queue-badge");
        queue_badge.set_halign(gtk::Align::End);
        queue_badge.set_valign(gtk::Align::Start);
        queue_badge.set_margin_top(4);
        queue_badge.set_margin_end(4);
        queue_badge.set_can_target(false);
        queue_badge.set_visible(false);
        widgets::apply_numerals(&queue_badge);

        let queue_overlay = gtk::Overlay::new();
        queue_overlay.set_child(Some(&queue_button));
        queue_overlay.add_overlay(&queue_badge);
        queue_overlay.set_halign(gtk::Align::Center);

        let footer = gtk::Box::new(gtk::Orientation::Vertical, 6);
        footer.add_css_class("hd-dock-footer");
        footer.set_halign(gtk::Align::Center);
        footer.append(&theme_button);
        footer.append(&queue_overlay);

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        widget.add_css_class("hd-dock");
        widget.set_size_request(68, -1);
        widget.set_hexpand(false);
        widget.set_vexpand(true);
        widget.append(&brand);
        widget.append(&list);
        widget.append(&footer);

        let syncing = Rc::new(Cell::new(false));
        let queue_active = Rc::new(Cell::new(false));

        {
            let list_c = list.clone();
            let queue_active_c = queue_active.clone();
            let queue_button_c = queue_button.clone();
            list.connect_row_selected(move |_, row| {
                if row.is_some() {
                    queue_active_c.set(false);
                }
                sync_active_classes(&list_c, queue_active_c.get(), &queue_button_c);
            });
        }

        if let Some(first) = list.row_at_index(0) {
            list.select_row(Some(&first));
        }
        sync_active_classes(&list, false, &queue_button);

        Self {
            widget,
            list,
            brand,
            theme_button,
            queue_button,
            queue_badge,
            syncing,
            queue_active,
        }
    }

    pub fn syncing(&self) -> bool {
        self.syncing.get()
    }

    pub fn selected_id(&self) -> String {
        if self.queue_active.get() {
            return "queue".into();
        }
        self.list
            .selected_row()
            .map(|row| row.widget_name().to_string())
            .unwrap_or_else(|| "library".into())
    }

    /// Selects the visible dock destination. Discover tab ids map to the
    /// Discover row, while the dedicated Favorites page selects its own row.
    pub fn select(&self, id: &str) {
        let mapped = map_destination(id);
        self.syncing.set(true);
        if mapped == "queue" {
            self.queue_active.set(true);
            self.list.unselect_all();
        } else {
            self.queue_active.set(false);
            let mut index = 0;
            let mut selected = None;
            while let Some(row) = self.list.row_at_index(index) {
                if row.widget_name() == mapped {
                    selected = Some(row);
                    break;
                }
                index += 1;
            }
            if let Some(row) = selected {
                self.list.select_row(Some(&row));
            }
        }
        sync_active_classes(&self.list, self.queue_active.get(), &self.queue_button);
        self.syncing.set(false);
    }

    pub fn set_theme(&self, preference: ThemePreference) {
        self.theme_button.set_icon_name(preference.icon_name());
        let tooltip = format!(
            "{} — click for {}",
            preference.label(),
            preference.cycle().label()
        );
        self.theme_button.set_tooltip_text(Some(&tooltip));
        widgets::set_accessible(&self.theme_button, &tooltip, None);
    }

    pub fn set_queue_count(&self, count: usize) {
        if count == 0 {
            self.queue_badge.set_visible(false);
            self.queue_button.set_tooltip_text(Some("Open queue"));
            widgets::set_accessible(&self.queue_button, "Queue", Some("The queue is empty"));
        } else {
            let text = if count > 99 {
                "99+".to_string()
            } else {
                count.to_string()
            };
            self.queue_badge.set_text(&text);
            self.queue_badge.set_visible(true);
            let tooltip = format!(
                "Open queue — {} queued",
                crate::utils::text::count_label(count as i64, "track", "tracks")
            );
            self.queue_button.set_tooltip_text(Some(&tooltip));
            widgets::set_accessible(&self.queue_button, "Queue", Some(&tooltip));
        }
    }
}

impl Default for Sidebar {
    fn default() -> Self {
        Self::new()
    }
}

fn map_destination(id: &str) -> &str {
    match id {
        "recent" | "added" | "library" | "discover" => "library",
        "favorites" => "favorites",
        "queue" => "queue",
        other => other,
    }
}

fn sync_active_classes(list: &gtk::ListBox, queue_active: bool, queue_button: &gtk::Button) {
    let selected = list.selected_row();
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        let active = !queue_active
            && selected
                .as_ref()
                .map(|selected| selected == &row)
                .unwrap_or(false);
        if let Some(content) = row.child().and_downcast::<gtk::Box>() {
            if active {
                content.add_css_class("hd-active");
            } else {
                content.remove_css_class("hd-active");
            }
        }
        index += 1;
    }
    if queue_active {
        queue_button.add_css_class("hd-active");
    } else {
        queue_button.remove_css_class("hd-active");
    }
}
