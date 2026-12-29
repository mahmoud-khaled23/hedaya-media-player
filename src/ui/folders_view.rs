use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::ui::library_view::empty_page;
use crate::ui::widgets;
use crate::utils::time::format_unix;

#[derive(Clone, Debug)]
pub struct FolderItem {
    pub id: i64,
    pub path: String,
    pub last_scanned: Option<i64>,
}

#[derive(Clone)]
struct FolderWrap(FolderItem);

#[derive(Clone)]
pub struct FoldersView {
    pub widget: gtk::Box,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub add_button: gtk::Button,
    pub rescan_button: gtk::Button,
    pub remove_button: gtk::Button,
    pub restore_button: gtk::Button,
    pub status: gtk::Label,
    pub empty: adw::StatusPage,
    pub stack: gtk::Stack,
}

impl FoldersView {
    pub fn new() -> Self {
        let add_button = gtk::Button::with_label("Add Folder");
        add_button.add_css_class("hd-button");
        add_button.add_css_class("suggested-action");
        add_button.add_css_class("hd-primary");
        add_button.set_tooltip_text(Some("Add a music folder"));
        let rescan_button = gtk::Button::with_label("Rescan");
        rescan_button.add_css_class("hd-button");
        rescan_button.set_tooltip_text(Some("Rescan the selected folder, or every folder"));
        let remove_button = gtk::Button::with_label("Remove from Library");
        remove_button.add_css_class("hd-button");
        remove_button
            .set_tooltip_text(Some("Stop scanning this folder. Music files stay on disk."));
        let restore_button = gtk::Button::with_label("Restore Removed Tracks");
        restore_button.add_css_class("hd-button");
        restore_button.set_tooltip_text(Some(
            "Allow previously removed tracks to be indexed again on the next scan",
        ));

        let actions = gtk::FlowBox::new();
        actions.add_css_class("hd-action-flow");
        actions.set_selection_mode(gtk::SelectionMode::None);
        actions.set_max_children_per_line(4);
        actions.set_min_children_per_line(1);
        actions.set_column_spacing(8);
        actions.set_row_spacing(6);
        actions.set_halign(gtk::Align::Start);
        actions.append(&add_button);
        actions.append(&rescan_button);
        actions.append(&remove_button);
        actions.append(&restore_button);

        let status = gtk::Label::new(Some(""));
        status.set_xalign(0.0);
        status.add_css_class("hd-status");
        status.add_css_class("hd-caption");
        status.set_wrap(true);
        widgets::apply_numerals(&status);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        selection.set_autoselect(false);
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let outer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            row.set_hexpand(true);
            row.add_css_class("hd-folder-row");

            let icon_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            icon_box.add_css_class("hd-folder-icon");
            icon_box.set_valign(gtk::Align::Center);
            let icon = gtk::Image::from_icon_name("folder-symbolic");
            icon.set_pixel_size(18);
            icon.set_halign(gtk::Align::Center);
            icon.set_valign(gtk::Align::Center);
            icon_box.append(&icon);

            let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
            text.set_hexpand(true);
            text.set_valign(gtk::Align::Center);
            let path = gtk::Label::new(None);
            path.set_xalign(0.0);
            path.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            path.set_widget_name("path");
            path.add_css_class("hd-card-title");
            let meta = gtk::Label::new(None);
            meta.set_xalign(0.0);
            meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
            meta.set_widget_name("meta");
            meta.add_css_class("hd-card-subtitle");
            widgets::apply_numerals(&meta);
            text.append(&path);
            text.append(&meta);

            let dot = widgets::palette_dot("folder");
            dot.set_widget_name("palette-dot");
            dot.set_valign(gtk::Align::Center);

            row.append(&icon_box);
            row.append(&text);
            row.append(&dot);
            outer.append(&row);
            item.set_child(Some(&outer));
            item.set_activatable(true);
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let Some(row) = item.child().and_downcast::<gtk::Box>() else {
                return;
            };
            let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            let folder = obj.borrow::<FolderWrap>();
            row.set_widget_name(&format!("pos-{}", item.position()));
            if let Some(dot) = widgets::find_named::<gtk::Box>(&row, "palette-dot") {
                widgets::apply_palette_class(&dot, &format!("folder|{}", folder.0.path));
            }
            if let Some(path) = widgets::find_named::<gtk::Label>(&row, "path") {
                path.set_text(&folder.0.path);
            }
            let scanned = folder
                .0
                .last_scanned
                .map(format_unix)
                .unwrap_or_else(|| "Not scanned yet".into());
            let meta = format!("Last scanned: {scanned}");
            if let Some(meta_label) = widgets::find_named::<gtk::Label>(&row, "meta") {
                meta_label.set_text(&meta);
            }
            row.set_tooltip_text(Some(&folder.0.path));
            widgets::set_accessible(
                &row,
                &widgets::card_accessible_label(&folder.0.path, &meta),
                Some("Music folder"),
            );
        });

        let list = gtk::ListView::new(Some(selection), Some(factory));
        list.add_css_class("hd-folder-list");
        list.set_vexpand(true);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let empty = empty_page(
            "folder-symbolic",
            "No music folders",
            "Add a folder to scan. Removing a folder later only stops library scanning; files are left untouched.",
        );
        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&scrolled, Some("list"));
        stack.add_named(&empty, Some("empty"));

        let heading = widgets::page_heading(
            "Folders",
            "Hedaya indexes music where it lives — adding or removing a folder never moves or deletes your files.",
        );

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 10);
        widget.add_css_class("hd-page");
        widget.set_vexpand(true);
        widget.append(&heading);
        widget.append(&actions);
        widget.append(&status);
        widget.append(&stack);

        Self {
            widget,
            list,
            store,
            add_button,
            rescan_button,
            remove_button,
            restore_button,
            status,
            empty,
            stack,
        }
    }

    pub fn set_folders(&self, folders: &[FolderItem], exclusions: i64) {
        self.store.remove_all();
        for folder in folders {
            self.store
                .append(&glib::BoxedAnyObject::new(FolderWrap(folder.clone())));
        }
        let restore = if exclusions == 1 {
            "1 removed track can be restored".to_string()
        } else if exclusions > 1 {
            format!("{exclusions} removed tracks can be restored")
        } else {
            "No removed tracks".to_string()
        };
        self.status.set_text(&format!(
            "{} · {restore}",
            match folders.len() {
                0 => "No folders".to_string(),
                1 => "1 folder".to_string(),
                n => format!("{n} folders"),
            }
        ));
        self.restore_button.set_sensitive(exclusions > 0);
        self.stack
            .set_visible_child_name(if folders.is_empty() { "empty" } else { "list" });
    }

    pub fn selected_folder(&self) -> Option<FolderItem> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let folder = boxed.borrow::<FolderWrap>().0.clone();
        Some(folder)
    }
}

impl Default for FoldersView {
    fn default() -> Self {
        Self::new()
    }
}
