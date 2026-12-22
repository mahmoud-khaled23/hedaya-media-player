use gtk::prelude::*;

use crate::models::Track;
use crate::utils::time::format_ms;

#[derive(Clone)]
pub struct LibraryView {
    pub widget: gtk::Box,
    pub search: gtk::SearchEntry,
    pub sort: gtk::DropDown,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub status: gtk::Label,
    pub play_btn: gtk::Button,
    pub play_next_btn: gtk::Button,
    pub queue_btn: gtk::Button,
    pub playlist_btn: gtk::Button,
}

impl LibraryView {
    pub fn new() -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Search library"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Search by title, artist, or album"));

        let sort = gtk::DropDown::from_strings(&["Title", "Artist", "Album", "Date Added"]);
        sort.set_tooltip_text(Some("Sort tracks"));

        let status = gtk::Label::new(Some("No tracks yet"));
        status.set_xalign(0.0);
        status.add_css_class("dim-label");

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        let factory = track_factory();
        let list = gtk::ListView::new(Some(selection), Some(factory));
        list.add_css_class("boxed-list");
        list.set_vexpand(true);

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();

        let play_btn = gtk::Button::with_label("Play");
        let play_next_btn = gtk::Button::with_label("Play Next");
        let queue_btn = gtk::Button::with_label("Add to Queue");
        let playlist_btn = gtk::Button::with_label("Add to Playlist");
        play_btn.set_tooltip_text(Some("Play the selected track"));
        play_next_btn.set_tooltip_text(Some("Play the selected track next"));
        queue_btn.set_tooltip_text(Some("Add the selected track to the queue"));
        playlist_btn.set_tooltip_text(Some("Add the selected track to a playlist"));

        let controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        controls.append(&search);
        controls.append(&sort);

        let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        actions.append(&play_btn);
        actions.append(&play_next_btn);
        actions.append(&queue_btn);
        actions.append(&playlist_btn);

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
        widget.set_margin_top(8);
        widget.set_margin_bottom(8);
        widget.set_margin_start(8);
        widget.set_margin_end(8);
        widget.append(&controls);
        widget.append(&actions);
        widget.append(&status);
        widget.append(&scrolled);

        Self {
            widget,
            search,
            sort,
            list,
            store,
            status,
            play_btn,
            play_next_btn,
            queue_btn,
            playlist_btn,
        }
    }

    pub fn set_tracks(&self, tracks: &[Track]) {
        self.store.remove_all();
        for track in tracks {
            self.store.append(&glib::BoxedAnyObject::new(track.clone()));
        }
        let count = tracks.len();
        self.status.set_text(&match count {
            0 => "No tracks in the library".to_string(),
            1 => "1 track".to_string(),
            n => format!("{n} tracks"),
        });
    }

    pub fn selected_track(&self) -> Option<Track> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let track = boxed.borrow::<Track>().clone();
        Some(track)
    }
}

pub fn track_factory() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        row.set_margin_top(6);
        row.set_margin_bottom(6);
        row.set_margin_start(8);
        row.set_margin_end(8);

        let art = gtk::Image::from_icon_name("audio-x-generic-symbolic");
        art.set_pixel_size(36);
        art.set_widget_name("art");

        let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
        text.set_hexpand(true);
        let title = gtk::Label::new(None);
        title.set_xalign(0.0);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        title.set_widget_name("title");
        let subtitle = gtk::Label::new(None);
        subtitle.set_xalign(0.0);
        subtitle.add_css_class("dim-label");
        subtitle.set_ellipsize(gtk::pango::EllipsizeMode::End);
        subtitle.set_widget_name("subtitle");
        text.append(&title);
        text.append(&subtitle);

        let duration = gtk::Label::new(None);
        duration.add_css_class("dim-label");
        duration.set_widget_name("duration");

        row.append(&art);
        row.append(&text);
        row.append(&duration);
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
        let track = obj.borrow::<Track>();
        if let Some(art) = find_named::<gtk::Image>(&row, "art") {
            if let Some(path) = &track.artwork_path {
                if std::path::Path::new(path).exists() {
                    art.set_from_file(Some(path));
                } else {
                    art.set_icon_name(Some("audio-x-generic-symbolic"));
                }
            } else {
                art.set_icon_name(Some("audio-x-generic-symbolic"));
            }
        }
        if let Some(title) = find_named::<gtk::Label>(&row, "title") {
            title.set_text(track.display_title());
        }
        if let Some(subtitle) = find_named::<gtk::Label>(&row, "subtitle") {
            subtitle.set_text(&format!(
                "{} · {} · {}",
                track.display_artist(),
                track.display_album(),
                track.format
            ));
        }
        if let Some(duration) = find_named::<gtk::Label>(&row, "duration") {
            duration.set_text(&format_ms(track.duration_ms));
        }
        row.set_tooltip_text(Some(&format!(
            "{}\n{}\n{}",
            track.display_title(),
            track.display_artist(),
            track.path
        )));
    });
    factory
}

fn find_named<T: IsA<gtk::Widget> + glib::types::StaticType>(
    container: &gtk::Box,
    name: &str,
) -> Option<T> {
    let mut child = container.first_child();
    while let Some(widget) = child {
        if widget.widget_name() == name {
            return widget.downcast::<T>().ok();
        }
        if let Some(inner) = widget.downcast_ref::<gtk::Box>() {
            if let Some(found) = find_named::<T>(inner, name) {
                return Some(found);
            }
        }
        child = widget.next_sibling();
    }
    None
}

use gtk::glib;
use gtk::gio;
use gtk::prelude::IsA;
