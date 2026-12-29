use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;

use crate::models::{Playlist, Track};
use crate::ui::library_view::{empty_page, fill_store, selected_tracks, track_list_view};
use crate::ui::playback_highlight::PlaybackHighlight;
use crate::ui::widgets::{self, Cover};
use crate::utils::text::count_label;

#[derive(Clone)]
struct PlaylistWrap(Playlist);

#[derive(Clone)]
pub struct PlaylistView {
    pub widget: gtk::Stack,
    pub list: gtk::ListView,
    pub store: gio::ListStore,
    pub new_button: gtk::Button,
    pub detail_title: gtk::Label,
    pub detail_meta: gtk::Label,
    pub detail_list: gtk::ListView,
    pub detail_store: gio::ListStore,
    pub back: gtk::Button,
    pub play_button: gtk::Button,
    pub rename_button: gtk::Button,
    pub delete_button: gtk::Button,
    pub add_queue_button: gtk::Button,
    pub empty: adw::StatusPage,
    pub browse_stack: gtk::Stack,
    pub detail_empty: adw::StatusPage,
    pub detail_stack: gtk::Stack,
    pub banner: gtk::Box,
    pub detail_cover: Cover,
}

impl PlaylistView {
    pub fn new(highlight: &PlaybackHighlight) -> Self {
        let new_button = gtk::Button::with_label("New Playlist");
        new_button.add_css_class("hd-button");
        new_button.add_css_class("suggested-action");
        new_button.add_css_class("hd-primary");
        new_button.set_tooltip_text(Some("Create a playlist (Ctrl+N)"));
        new_button.set_valign(gtk::Align::Center);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        selection.set_autoselect(false);
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let outer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
            let card = gtk::Box::new(gtk::Orientation::Horizontal, 12);
            card.set_hexpand(true);
            card.add_css_class("hd-playlist-card-row");

            let cover = Cover::new(52, "media-playlist-consecutive-symbolic", "hedaya-playlist");
            cover.widget.add_css_class("hd-row-cover");
            cover.widget.set_halign(gtk::Align::Start);
            cover.widget.set_valign(gtk::Align::Center);
            cover.widget.set_hexpand(false);
            cover.widget.set_hexpand_set(true);

            let text = gtk::Box::new(gtk::Orientation::Vertical, 3);
            text.set_hexpand(true);
            text.set_valign(gtk::Align::Center);

            let name = gtk::Label::new(None);
            name.set_xalign(0.0);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_widget_name("name");
            name.add_css_class("hd-card-title");

            let meta_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            let dot = widgets::palette_dot("hedaya-playlist");
            dot.set_widget_name("palette-dot");
            let meta = gtk::Label::new(None);
            meta.set_xalign(0.0);
            meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
            meta.add_css_class("hd-card-subtitle");
            meta.set_widget_name("meta");
            widgets::apply_numerals(&meta);
            meta_row.append(&dot);
            meta_row.append(&meta);

            text.append(&name);
            text.append(&meta_row);

            let chevron = gtk::Image::from_icon_name("go-next-symbolic");
            chevron.set_pixel_size(16);
            chevron.add_css_class("dim-label");
            chevron.set_valign(gtk::Align::Center);

            card.append(&cover.widget);
            card.append(&text);
            card.append(&chevron);
            outer.append(&card);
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
            let playlist = obj.borrow::<PlaylistWrap>();
            row.set_widget_name(&format!("pos-{}", item.position()));
            let seed = widgets::playlist_seed(&playlist.0.name);
            widgets::set_cover_artwork(&row, None, Some(&seed), 96);
            if let Some(dot) = widgets::find_named::<gtk::Box>(&row, "palette-dot") {
                widgets::apply_palette_class(&dot, &seed);
            }
            if let Some(name) = widgets::find_named::<gtk::Label>(&row, "name") {
                name.set_text(&playlist.0.name);
            }
            let meta = count_label(playlist.0.track_count, "track", "tracks");
            if let Some(meta_label) = widgets::find_named::<gtk::Label>(&row, "meta") {
                meta_label.set_text(&meta);
            }
            row.set_tooltip_text(Some(&format!("{}\n{meta}", playlist.0.name)));
            widgets::set_accessible(
                &row,
                &widgets::card_accessible_label(&playlist.0.name, &meta),
                Some("Playlist"),
            );
        });
        let list = gtk::ListView::new(Some(selection), Some(factory));
        list.add_css_class("hd-playlist-list");
        list.set_vexpand(true);
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let list_shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list_shell.add_css_class("hd-list-shell");
        list_shell.set_vexpand(true);
        list_shell.append(&scrolled);
        let empty = empty_page(
            "view-list-symbolic",
            "No playlists",
            "Create a playlist to group tracks. Ctrl+N also creates a playlist.",
        );
        let browse_stack = gtk::Stack::new();
        browse_stack.set_vexpand(true);
        browse_stack.add_named(&list_shell, Some("list"));
        browse_stack.add_named(&empty, Some("empty"));
        let heading = widgets::page_heading(
            "Playlists",
            "Build mixes for every mood. Tracks stay in your library.",
        );
        let heading_row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        heading_row.append(&heading);
        heading_row.append(&new_button);
        let browse = gtk::Box::new(gtk::Orientation::Vertical, 12);
        browse.add_css_class("hd-page");
        browse.set_vexpand(true);
        browse.append(&heading_row);
        browse.append(&browse_stack);

        let back = widgets::icon_button("go-previous-symbolic", "Back to playlists");
        back.set_valign(gtk::Align::Start);

        let detail_cover = Cover::new(
            112,
            "media-playlist-consecutive-symbolic",
            "hedaya-playlist",
        );
        detail_cover.widget.set_halign(gtk::Align::Center);
        detail_cover.widget.set_valign(gtk::Align::Center);

        let eyebrow = gtk::Label::new(Some("PLAYLIST"));
        eyebrow.set_xalign(0.0);
        eyebrow.add_css_class("hd-eyebrow");
        eyebrow.add_css_class("hd-banner-eyebrow");

        let detail_title = gtk::Label::new(Some("Playlist"));
        detail_title.add_css_class("hd-banner-title");
        detail_title.set_hexpand(true);
        detail_title.set_xalign(0.0);
        detail_title.set_wrap(true);
        detail_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        detail_title.set_lines(2);

        let detail_meta = gtk::Label::new(Some(""));
        detail_meta.set_xalign(0.0);
        detail_meta.add_css_class("hd-banner-meta");

        let play_button = gtk::Button::with_label("Play");
        play_button.set_widget_name("play-playlist");
        play_button.add_css_class("hd-button");
        play_button.add_css_class("suggested-action");
        play_button.add_css_class("hd-primary");
        play_button.set_tooltip_text(Some("Play this playlist"));
        let add_queue_button = gtk::Button::with_label("Add to Queue");
        add_queue_button.set_widget_name("queue-playlist");
        add_queue_button.add_css_class("hd-button");
        add_queue_button.set_tooltip_text(Some("Add this playlist to the queue"));
        let rename_button = gtk::Button::with_label("Rename");
        rename_button.set_widget_name("rename-playlist");
        rename_button.add_css_class("hd-button");
        rename_button.set_tooltip_text(Some("Rename this playlist"));
        let delete_button = gtk::Button::with_label("Delete");
        delete_button.set_widget_name("delete-playlist");
        delete_button.add_css_class("hd-button");
        delete_button.add_css_class("destructive-action");
        delete_button.set_tooltip_text(Some("Delete this playlist"));

        let banner_actions = gtk::FlowBox::new();
        banner_actions.add_css_class("hd-action-flow");
        banner_actions.set_selection_mode(gtk::SelectionMode::None);
        banner_actions.set_max_children_per_line(4);
        banner_actions.set_min_children_per_line(1);
        banner_actions.set_column_spacing(8);
        banner_actions.set_row_spacing(6);
        banner_actions.set_halign(gtk::Align::Start);
        banner_actions.append(&play_button);
        banner_actions.append(&add_queue_button);
        banner_actions.append(&rename_button);
        banner_actions.append(&delete_button);

        let titles = gtk::Box::new(gtk::Orientation::Vertical, 4);
        titles.set_hexpand(true);
        titles.set_valign(gtk::Align::Center);
        titles.append(&eyebrow);
        titles.append(&detail_title);
        titles.append(&detail_meta);
        titles.append(&banner_actions);

        let banner_row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        banner_row.append(&detail_cover.widget);
        banner_row.append(&titles);

        let banner = gtk::Box::new(gtk::Orientation::Vertical, 10);
        banner.add_css_class("hd-banner");
        banner.add_css_class("hd-gradient");
        banner.add_css_class("hd-pal-3");
        let back_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        back_row.append(&back);
        banner.append(&back_row);
        banner.append(&banner_row);

        let (detail_list, detail_store) = track_list_view(highlight);
        let detail_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&detail_list)
            .build();
        let detail_shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        detail_shell.add_css_class("hd-list-shell");
        detail_shell.set_vexpand(true);
        detail_shell.append(&detail_scroll);
        let detail_empty = empty_page(
            "view-list-symbolic",
            "Empty playlist",
            "Add tracks from the library, or drag tracks onto this playlist.",
        );
        let detail_stack = gtk::Stack::new();
        detail_stack.set_vexpand(true);
        detail_stack.add_named(&detail_shell, Some("list"));
        detail_stack.add_named(&detail_empty, Some("empty"));
        detail_stack.set_visible_child_name("empty");

        let move_up = gtk::Button::with_label("Move Up");
        move_up.set_widget_name("move-up");
        move_up.add_css_class("hd-button");
        move_up.set_tooltip_text(Some("Move the selected track up"));
        let move_down = gtk::Button::with_label("Move Down");
        move_down.set_widget_name("move-down");
        move_down.add_css_class("hd-button");
        move_down.set_tooltip_text(Some("Move the selected track down"));
        let remove = gtk::Button::with_label("Remove from Playlist");
        remove.set_widget_name("remove-track");
        remove.add_css_class("hd-button");
        remove.set_tooltip_text(Some("Remove the selected tracks from this playlist"));
        let track_actions = gtk::FlowBox::new();
        track_actions.add_css_class("hd-action-flow");
        track_actions.set_selection_mode(gtk::SelectionMode::None);
        track_actions.set_max_children_per_line(3);
        track_actions.set_min_children_per_line(1);
        track_actions.set_column_spacing(8);
        track_actions.set_row_spacing(6);
        track_actions.set_halign(gtk::Align::Start);
        track_actions.append(&move_up);
        track_actions.append(&move_down);
        track_actions.append(&remove);

        let detail = gtk::Box::new(gtk::Orientation::Vertical, 12);
        detail.add_css_class("hd-page");
        detail.set_vexpand(true);
        detail.append(&banner);
        detail.append(&track_actions);
        detail.append(&detail_stack);

        let widget = gtk::Stack::new();
        widget.set_vexpand(true);
        widget.add_named(&browse, Some("browse"));
        widget.add_named(&detail, Some("detail"));
        widget.set_visible_child_name("browse");

        Self {
            widget,
            list,
            store,
            new_button,
            detail_title,
            detail_meta,
            detail_list,
            detail_store,
            back,
            play_button,
            rename_button,
            delete_button,
            add_queue_button,
            empty,
            browse_stack,
            detail_empty,
            detail_stack,
            banner,
            detail_cover,
        }
    }

    pub fn set_playlists(&self, playlists: &[Playlist]) {
        self.store.remove_all();
        for playlist in playlists {
            self.store
                .append(&glib::BoxedAnyObject::new(PlaylistWrap(playlist.clone())));
        }
        self.browse_stack
            .set_visible_child_name(if playlists.is_empty() {
                "empty"
            } else {
                "list"
            });
    }

    pub fn playlist_at(&self, position: u32) -> Option<Playlist> {
        let model = self.list.model()?;
        let item = model.item(position)?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let playlist = boxed.borrow::<PlaylistWrap>().0.clone();
        Some(playlist)
    }

    pub fn selected_playlist(&self) -> Option<Playlist> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let playlist = boxed.borrow::<PlaylistWrap>().0.clone();
        Some(playlist)
    }

    pub fn show_playlist(&self, playlist: &Playlist, tracks: &[Track]) {
        let seed = widgets::playlist_seed(&playlist.name);
        self.detail_title.set_text(&playlist.name);
        let meta = count_label(tracks.len() as i64, "track", "tracks");
        self.detail_meta.set_text(&meta);
        widgets::apply_palette_class(&self.banner, &seed);
        self.detail_cover.set_seed(&seed);
        self.detail_cover.set_artwork(None);
        widgets::set_accessible(
            &self.banner,
            &format!("Playlist {}", playlist.name),
            Some(&meta),
        );
        fill_store(&self.detail_store, tracks);
        self.detail_stack
            .set_visible_child_name(if tracks.is_empty() { "empty" } else { "list" });
        self.widget.set_visible_child_name("detail");
    }

    pub fn show_browse(&self) {
        self.widget.set_visible_child_name("browse");
    }

    pub fn selected_detail_track(&self) -> Option<Track> {
        selected_tracks(&self.detail_list).into_iter().next()
    }

    pub fn selected_detail_tracks(&self) -> Vec<Track> {
        selected_tracks(&self.detail_list)
    }

    pub fn action_button(&self, name: &str) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        widgets::find_named(&detail, name)
    }
}

impl Default for PlaylistView {
    fn default() -> Self {
        Self::new(&PlaybackHighlight::new())
    }
}
