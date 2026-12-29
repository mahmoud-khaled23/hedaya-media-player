use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::models::{Artist, Track};
use crate::ui::library_view::{empty_page, fill_store, selected_tracks, track_list_view};
use crate::ui::playback_highlight::PlaybackHighlight;
use crate::ui::widgets::{self, Cover};
use crate::utils::text::count_label;

#[derive(Clone)]
struct ArtistWrap(Artist);

#[derive(Clone)]
pub struct ArtistView {
    pub widget: gtk::Stack,
    pub list: gtk::GridView,
    pub store: gio::ListStore,
    pub search: gtk::SearchEntry,
    pub detail_title: gtk::Label,
    pub detail_meta: gtk::Label,
    pub detail_list: gtk::ListView,
    pub detail_store: gio::ListStore,
    pub back: gtk::Button,
    pub browse_stack: gtk::Stack,
    pub banner: gtk::Box,
    pub detail_cover: Cover,
}

impl ArtistView {
    pub fn new(highlight: &PlaybackHighlight) -> Self {
        let search = gtk::SearchEntry::new();
        search.set_placeholder_text(Some("Filter artists"));
        search.set_hexpand(true);
        search.set_tooltip_text(Some("Filter artists by name"));
        search.add_css_class("hd-search");
        search.set_size_request(320, -1);

        let store = gio::ListStore::new::<glib::BoxedAnyObject>();
        let selection = gtk::SingleSelection::new(Some(store.clone()));
        selection.set_autoselect(false);
        let factory = gtk::SignalListItemFactory::new();
        factory.connect_setup(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let card = gtk::Box::new(gtk::Orientation::Vertical, 5);
            card.set_size_request(156, -1);
            card.add_css_class("hd-artist-card");
            card.set_halign(gtk::Align::Center);
            card.set_valign(gtk::Align::Start);

            let cover = Cover::new(132, "avatar-default-symbolic", "hedaya-artist");
            cover.widget.add_css_class("hd-avatar");
            cover.widget.set_halign(gtk::Align::Center);

            let name = gtk::Label::new(None);
            name.set_xalign(0.5);
            name.set_justify(gtk::Justification::Center);
            name.set_wrap(true);
            name.set_lines(2);
            name.set_ellipsize(gtk::pango::EllipsizeMode::End);
            name.set_widget_name("name");
            name.add_css_class("hd-card-title");

            let meta_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
            meta_row.set_halign(gtk::Align::Center);
            let dot = widgets::palette_dot("hedaya-artist");
            dot.set_widget_name("palette-dot");
            let meta = gtk::Label::new(None);
            meta.add_css_class("hd-card-subtitle");
            meta.set_ellipsize(gtk::pango::EllipsizeMode::End);
            meta.set_widget_name("meta");
            widgets::apply_numerals(&meta);
            meta_row.append(&dot);
            meta_row.append(&meta);

            card.append(&cover.widget);
            card.append(&name);
            card.append(&meta_row);
            item.set_child(Some(&card));
            item.set_activatable(true);
        });
        factory.connect_bind(|_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let Some(card) = item.child().and_downcast::<gtk::Box>() else {
                return;
            };
            let Some(obj) = item.item().and_downcast::<glib::BoxedAnyObject>() else {
                return;
            };
            let artist = obj.borrow::<ArtistWrap>();
            card.set_widget_name(&format!("pos-{}", item.position()));
            let seed = widgets::artist_seed(&artist.0.name);
            widgets::set_cover_artwork(&card, artist.0.artwork_path.as_deref(), Some(&seed), 220);
            if let Some(dot) = widgets::find_named::<gtk::Box>(&card, "palette-dot") {
                widgets::apply_palette_class(&dot, &seed);
            }
            if let Some(name) = widgets::find_named::<gtk::Label>(&card, "name") {
                name.set_text(&artist.0.name);
            }
            let meta = format!(
                "{} · {}",
                count_label(artist.0.album_count, "album", "albums"),
                count_label(artist.0.track_count, "track", "tracks")
            );
            if let Some(meta_label) = widgets::find_named::<gtk::Label>(&card, "meta") {
                meta_label.set_text(&meta);
            }
            card.set_tooltip_text(Some(&format!("{}\n{meta}", artist.0.name)));
            widgets::set_accessible(
                &card,
                &widgets::card_accessible_label(&artist.0.name, &meta),
                Some("Artist"),
            );
        });

        let list = gtk::GridView::new(Some(selection), Some(factory));
        list.set_max_columns(8);
        list.set_min_columns(1);
        list.add_css_class("hd-artist-grid");
        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vexpand(true)
            .child(&list)
            .build();
        let empty = empty_page(
            "avatar-default-symbolic",
            "No artists",
            "Artists appear here after Hedaya scans your music folders.",
        );
        let browse_stack = gtk::Stack::new();
        browse_stack.set_vexpand(true);
        browse_stack.add_named(&scrolled, Some("list"));
        browse_stack.add_named(&empty, Some("empty"));

        let browse_heading = widgets::page_heading(
            "Artists",
            "Find everything by the voices and bands you love.",
        );
        let browse = gtk::Box::new(gtk::Orientation::Vertical, 10);
        browse.add_css_class("hd-page");
        browse.set_vexpand(true);
        browse.append(&browse_heading);
        browse.append(&search);
        browse.append(&browse_stack);

        let back = widgets::icon_button("go-previous-symbolic", "Back to artists");
        back.set_valign(gtk::Align::Start);

        let detail_cover = Cover::new(112, "avatar-default-symbolic", "hedaya-artist");
        detail_cover.widget.add_css_class("hd-avatar");
        detail_cover.widget.set_halign(gtk::Align::Center);
        detail_cover.widget.set_valign(gtk::Align::Center);

        let eyebrow = gtk::Label::new(Some("ARTIST"));
        eyebrow.set_xalign(0.0);
        eyebrow.add_css_class("hd-eyebrow");
        eyebrow.add_css_class("hd-banner-eyebrow");

        let detail_title = gtk::Label::new(Some("Artist"));
        detail_title.add_css_class("hd-banner-title");
        detail_title.set_xalign(0.0);
        detail_title.set_wrap(true);
        detail_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        detail_title.set_lines(2);
        detail_title.set_hexpand(true);

        let detail_meta = gtk::Label::new(Some(""));
        detail_meta.set_xalign(0.0);
        detail_meta.set_wrap(true);
        detail_meta.add_css_class("hd-banner-meta");

        let play = gtk::Button::with_label("Play Artist");
        play.set_widget_name("play-artist");
        play.add_css_class("hd-button");
        play.add_css_class("suggested-action");
        play.add_css_class("hd-primary");
        play.set_tooltip_text(Some("Play every track by this artist"));
        let queue = gtk::Button::with_label("Add Artist to Queue");
        queue.set_widget_name("queue-artist");
        queue.add_css_class("hd-button");
        queue.set_tooltip_text(Some("Add every track by this artist to the queue"));
        let actions = gtk::FlowBox::new();
        actions.add_css_class("hd-action-flow");
        actions.set_selection_mode(gtk::SelectionMode::None);
        actions.set_max_children_per_line(2);
        actions.set_min_children_per_line(1);
        actions.set_column_spacing(8);
        actions.set_row_spacing(6);
        actions.set_halign(gtk::Align::Start);
        actions.append(&play);
        actions.append(&queue);

        let titles = gtk::Box::new(gtk::Orientation::Vertical, 4);
        titles.set_hexpand(true);
        titles.set_valign(gtk::Align::Center);
        titles.append(&eyebrow);
        titles.append(&detail_title);
        titles.append(&detail_meta);
        titles.append(&actions);

        let banner_row = gtk::Box::new(gtk::Orientation::Horizontal, 18);
        banner_row.append(&detail_cover.widget);
        banner_row.append(&titles);

        let banner = gtk::Box::new(gtk::Orientation::Vertical, 10);
        banner.add_css_class("hd-banner");
        banner.add_css_class("hd-gradient");
        banner.add_css_class("hd-pal-1");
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
        let list_shell = gtk::Box::new(gtk::Orientation::Vertical, 0);
        list_shell.add_css_class("hd-list-shell");
        list_shell.set_vexpand(true);
        list_shell.append(&detail_scroll);

        let detail = gtk::Box::new(gtk::Orientation::Vertical, 12);
        detail.add_css_class("hd-page");
        detail.set_vexpand(true);
        detail.append(&banner);
        detail.append(&list_shell);

        let widget = gtk::Stack::new();
        widget.set_vexpand(true);
        widget.add_named(&browse, Some("browse"));
        widget.add_named(&detail, Some("detail"));
        widget.set_visible_child_name("browse");

        Self {
            widget,
            list,
            store,
            search,
            detail_title,
            detail_meta,
            detail_list,
            detail_store,
            back,
            browse_stack,
            banner,
            detail_cover,
        }
    }

    pub fn set_artists(&self, artists: &[Artist]) {
        self.store.remove_all();
        for artist in artists {
            self.store
                .append(&glib::BoxedAnyObject::new(ArtistWrap(artist.clone())));
        }
        self.browse_stack
            .set_visible_child_name(if artists.is_empty() { "empty" } else { "list" });
    }

    pub fn selected_artist(&self) -> Option<Artist> {
        let selection = self.list.model()?.downcast::<gtk::SingleSelection>().ok()?;
        let item = selection.selected_item()?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let artist = boxed.borrow::<ArtistWrap>().0.clone();
        Some(artist)
    }

    pub fn artist_at(&self, position: u32) -> Option<Artist> {
        let model = self.list.model()?;
        let item = model.item(position)?;
        let boxed = item.downcast::<glib::BoxedAnyObject>().ok()?;
        let artist = boxed.borrow::<ArtistWrap>().0.clone();
        Some(artist)
    }

    pub fn show_artist(&self, artist: &Artist, tracks: &[Track]) {
        let seed = widgets::artist_seed(&artist.name);
        self.detail_title.set_text(&artist.name);
        let meta = format!(
            "{} · {}",
            count_label(artist.album_count, "album", "albums"),
            count_label(artist.track_count, "track", "tracks")
        );
        self.detail_meta.set_text(&meta);
        widgets::apply_palette_class(&self.banner, &seed);
        self.detail_cover.set_seed(&seed);
        self.detail_cover
            .set_artwork(artist.artwork_path.as_deref());
        widgets::set_accessible(
            &self.banner,
            &format!("Artist {}", artist.name),
            Some(&meta),
        );
        fill_store(&self.detail_store, tracks);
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

    pub fn play_artist_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        widgets::find_named(&detail, "play-artist")
    }

    pub fn queue_artist_button(&self) -> Option<gtk::Button> {
        let detail = self.widget.child_by_name("detail")?;
        widgets::find_named(&detail, "queue-artist")
    }
}

impl Default for ArtistView {
    fn default() -> Self {
        Self::new(&PlaybackHighlight::new())
    }
}
