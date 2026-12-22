use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::ui::library_view::empty_page;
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
        add_button.add_css_class("suggested-action");
        add_button.set_tooltip_text(Some("Add a music folder"));
        let rescan_button = gtk::Button::with_label("Rescan");
        rescan_button.set_tooltip_text(Some("Rescan the selected folder, or every folder"));
        let remove_button = gtk::Button::with_label("Remove from Library");
        remove_button
            .set_tooltip_text(Some("Stop scanning this folder. Music files stay on disk."));
        let restore_button = gtk::Button::with_label("Restore Removed Tracks");
        restore_button.set_tooltip_text(Some(
            "Allow previously removed tracks to be indexed again on the next scan",
        ));

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&add_button);
        actions.append(&rescan_button);
        actions.append(&remove_button);
        actions.append(&restore_button);

        let status = gtk::Label::new(Some(""));
        status.set_xalign(0.0);
        status.add_css_class("dim-label");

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
            let path = gtk::Label::new(None);
            path.set_xalign(0.0);
            path.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
            path.set_widget_name("path");
            let meta = gtk::Label::new(None);
            meta.set_xalign(0.0);
            meta.add_css_class("dim-label");
            meta.set_widget_name("meta");
            row.append(&path);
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
            let folder = obj.borrow::<FolderWrap>();
            if let Some(path) = child_label(&row, "path") {
                path.set_text(&folder.0.path);
            }
            if let Some(meta) = child_label(&row, "meta") {
                let scanned = folder
                    .0
                    .last_scanned
                    .map(format_unix)
                    .unwrap_or_else(|| "Not scanned yet".into());
                meta.set_text(&format!("Last scanned: {scanned}"));
            }
            row.set_tooltip_text(Some(&folder.0.path));
        });

        let list = gtk::ListView::new(Some(selection), Some(factory));
        list.add_css_class("boxed-list");
        let scrolled = gtk::ScrolledWindow::builder()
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

fn child_label(container: &gtk::Box, name: &str) -> Option<gtk::Label> {
    let mut child = container.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            return widget.downcast::<gtk::Label>().ok();
        }
        child = widget.next_sibling();
    }
    None
}
