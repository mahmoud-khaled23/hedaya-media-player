use std::cell::RefCell;
use std::rc::Rc;

use gtk::prelude::*;

use crate::models::{Album, Track};
use crate::ui::collection_view::CollectionView;
use crate::ui::library_view::LibraryView;
use crate::ui::widgets::{self, Cover};
use crate::utils::text::count_label;

#[derive(Clone)]
pub struct DiscoverView {
    pub widget: gtk::Box,
    pub stack: gtk::Stack,
    pub library_tab: gtk::ToggleButton,
    pub favorites_tab: gtk::ToggleButton,
    pub recent_tab: gtk::ToggleButton,
    pub added_tab: gtk::ToggleButton,
    pub library: LibraryView,
    pub favorites: CollectionView,
    pub recent: CollectionView,
    pub added: CollectionView,
    pub hero: gtk::Box,
    pub hero_cover: Cover,
    pub hero_title: gtk::Label,
    pub hero_artist: gtk::Label,
    pub hero_meta: gtk::Label,
    pub hero_play: gtk::Button,
    pub hero_open: gtk::Button,
    pub favorite_tile: gtk::Button,
    pub favorite_count: gtk::Label,
    pub stat_big: gtk::Label,
    pub stat_caption: gtk::Label,
    pub recent_tile: gtk::Button,
    pub recent_title: gtk::Label,
    pub recent_artist: gtk::Label,
    bento: gtk::Box,
    side: gtk::Box,
    side_row: gtk::Box,
    hero_text: gtk::Box,
    hero_layout: gtk::Box,
    featured: Rc<RefCell<Option<Album>>>,
}

impl DiscoverView {
    pub fn new(
        library: LibraryView,
        favorites: CollectionView,
        recent: CollectionView,
        added: CollectionView,
    ) -> Self {
        let heading = widgets::page_heading(
            "Discover",
            "Your library at a glance — pick up where you left off.",
        );
        let title = heading
            .first_child()
            .and_then(|child| child.downcast::<gtk::Label>().ok());
        if let Some(title) = title {
            title.remove_css_class("hd-page-title");
            title.add_css_class("hd-display");
        }
        let library_tab = widgets::pill_tab("Library", "Show all tracks");
        let favorites_tab = widgets::pill_tab("Favorites", "Show favorite tracks");
        let recent_tab = widgets::pill_tab("Recent", "Show recently played tracks");
        let added_tab = widgets::pill_tab("Added", "Show recently added tracks");
        library_tab.set_active(true);

        let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        tabs.add_css_class("hd-pill-tabs");
        tabs.set_halign(gtk::Align::End);
        tabs.set_valign(gtk::Align::Center);
        tabs.append(&library_tab);
        tabs.append(&favorites_tab);
        tabs.append(&recent_tab);
        tabs.append(&added_tab);

        heading.set_hexpand(true);
        let header = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        header.add_css_class("hd-discover-header");
        header.append(&heading);
        header.append(&tabs);

        // Library tab: asymmetric Bento hero above the full track browser.
        let hero_cover = Cover::new(132, "media-optical-symbolic", "hedaya-featured");
        hero_cover.widget.set_halign(gtk::Align::End);
        hero_cover.widget.set_valign(gtk::Align::Center);
        hero_cover.widget.set_size_request(132, 132);

        let hero_eyebrow = gtk::Label::new(Some("FEATURED ALBUM"));
        hero_eyebrow.set_xalign(0.0);
        hero_eyebrow.add_css_class("hd-eyebrow");
        hero_eyebrow.add_css_class("hd-hero-eyebrow");

        let hero_title = gtk::Label::new(Some("Your library"));
        hero_title.set_xalign(0.0);
        hero_title.set_wrap(true);
        hero_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        hero_title.set_lines(2);
        hero_title.add_css_class("hd-hero-title");

        let hero_artist = gtk::Label::new(Some("Add music to get started"));
        hero_artist.set_xalign(0.0);
        hero_artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        hero_artist.add_css_class("hd-hero-artist");

        let hero_meta = gtk::Label::new(Some(""));
        hero_meta.set_xalign(0.0);
        hero_meta.add_css_class("hd-hero-meta");

        let hero_play = widgets::primary_button("Play", "Play this album");
        hero_play.set_widget_name("hero-play");
        let hero_open = widgets::label_button("Open album", "Open this album");
        hero_open.set_widget_name("hero-open");
        hero_play.set_sensitive(false);
        hero_open.set_sensitive(false);
        let hero_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        hero_actions.append(&hero_play);
        hero_actions.append(&hero_open);

        let hero_text = gtk::Box::new(gtk::Orientation::Vertical, 6);
        hero_text.set_hexpand(true);
        hero_text.set_valign(gtk::Align::Center);
        hero_text.append(&hero_eyebrow);
        hero_text.append(&hero_title);
        hero_text.append(&hero_artist);
        hero_text.append(&hero_meta);
        hero_actions.set_margin_top(8);
        hero_text.append(&hero_actions);

        let hero_layout = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        hero_layout.set_hexpand(true);
        hero_layout.append(&hero_text);
        hero_layout.append(&hero_cover.widget);

        let hero = gtk::Box::new(gtk::Orientation::Vertical, 0);
        hero.add_css_class("hd-hero");
        hero.add_css_class("hd-gradient");
        hero.add_css_class("hd-pal-4");
        hero.set_hexpand(true);
        hero.append(&hero_layout);

        // Side tiles: favorite count, library stats, recent track.
        let favorite_eyebrow = gtk::Label::new(Some("FAVORITES"));
        favorite_eyebrow.set_xalign(0.0);
        favorite_eyebrow.add_css_class("hd-eyebrow");
        favorite_eyebrow.add_css_class("hd-tile-eyebrow");
        let favorite_count = gtk::Label::new(Some("0 tracks"));
        favorite_count.set_xalign(0.0);
        favorite_count.add_css_class("hd-tile-favorite-count");
        let favorite_caption = gtk::Label::new(Some("Open your starred tracks"));
        favorite_caption.set_xalign(0.0);
        favorite_caption.set_wrap(true);
        favorite_caption.add_css_class("hd-tile-caption");
        let favorite_content = gtk::Box::new(gtk::Orientation::Vertical, 2);
        favorite_content.append(&favorite_eyebrow);
        favorite_content.append(&favorite_count);
        favorite_content.append(&favorite_caption);
        let favorite_tile = gtk::Button::new();
        favorite_tile.set_child(Some(&favorite_content));
        favorite_tile.add_css_class("hd-tile");
        favorite_tile.add_css_class("hd-tile-favorite");
        favorite_tile.add_css_class("hd-tile-button");
        favorite_tile.set_hexpand(true);
        favorite_tile.set_tooltip_text(Some("Open favorites"));
        widgets::set_accessible(
            &favorite_tile,
            "Open favorites",
            Some("Shows tracks you marked as favorites"),
        );

        let stat_eyebrow = gtk::Label::new(Some("YOUR LIBRARY"));
        stat_eyebrow.set_xalign(0.0);
        stat_eyebrow.add_css_class("hd-eyebrow");
        stat_eyebrow.add_css_class("hd-tile-eyebrow");
        let stat_big = gtk::Label::new(Some("0 tracks"));
        stat_big.set_xalign(0.0);
        stat_big.add_css_class("hd-stat-big");
        let stat_caption = gtk::Label::new(Some("0 albums · 0 artists"));
        stat_caption.set_xalign(0.0);
        stat_caption.set_wrap(true);
        stat_caption.add_css_class("hd-tile-caption");
        let stat_tile = gtk::Box::new(gtk::Orientation::Vertical, 2);
        stat_tile.add_css_class("hd-tile");
        stat_tile.append(&stat_eyebrow);
        stat_tile.append(&stat_big);
        stat_tile.append(&stat_caption);

        let recent_eyebrow = gtk::Label::new(Some("JUMP BACK IN"));
        recent_eyebrow.set_xalign(0.0);
        recent_eyebrow.add_css_class("hd-eyebrow");
        recent_eyebrow.add_css_class("hd-tile-eyebrow");
        let recent_title = gtk::Label::new(Some("Nothing played yet"));
        recent_title.set_xalign(0.0);
        recent_title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        recent_title.add_css_class("hd-card-title");
        let recent_artist = gtk::Label::new(Some("Start listening to see it here"));
        recent_artist.set_xalign(0.0);
        recent_artist.set_ellipsize(gtk::pango::EllipsizeMode::End);
        recent_artist.add_css_class("hd-tile-caption");
        let recent_dot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        recent_dot.add_css_class("hd-recent-dot");
        recent_dot.set_size_request(8, 8);
        recent_dot.set_halign(gtk::Align::Start);
        let recent_content = gtk::Box::new(gtk::Orientation::Vertical, 2);
        recent_content.append(&recent_eyebrow);
        recent_content.append(&recent_title);
        recent_content.append(&recent_artist);
        let recent_tile = gtk::Button::new();
        recent_tile.set_child(Some(&recent_content));
        recent_tile.add_css_class("hd-tile");
        recent_tile.add_css_class("hd-tile-recent");
        recent_tile.add_css_class("hd-tile-button");
        recent_tile.set_hexpand(true);
        recent_tile.set_tooltip_text(Some("Open recently played tracks"));
        widgets::set_accessible(
            &recent_tile,
            "Open recently played tracks",
            Some("Continue listening from your history"),
        );

        let side_row = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        side_row.set_hexpand(true);
        side_row.append(&favorite_tile);
        side_row.append(&stat_tile);

        let side = gtk::Box::new(gtk::Orientation::Vertical, 10);
        side.add_css_class("hd-bento-side");
        side.set_size_request(280, -1);
        side.append(&side_row);
        side.append(&recent_tile);

        let bento = gtk::Box::new(gtk::Orientation::Horizontal, 14);
        bento.add_css_class("hd-bento");
        bento.append(&hero);
        bento.append(&side);

        library.set_embedded();
        let library_page = gtk::Box::new(gtk::Orientation::Vertical, 8);
        library_page.append(&bento);
        library_page.append(&library.widget);

        for collection in [&favorites, &recent, &added] {
            collection.widget.remove_css_class("hd-page");
            collection.widget.add_css_class("hd-embedded");
        }

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&library_page, Some("library"));
        stack.add_named(&favorites.widget, Some("favorites"));
        stack.add_named(&recent.widget, Some("recent"));
        stack.add_named(&added.widget, Some("added"));
        stack.set_visible_child_name("library");

        let widget = gtk::Box::new(gtk::Orientation::Vertical, 8);
        widget.add_css_class("hd-discover");
        widget.set_vexpand(true);
        widget.append(&header);
        widget.append(&stack);

        let view = Self {
            widget,
            stack,
            library_tab,
            favorites_tab,
            recent_tab,
            added_tab,
            library,
            favorites,
            recent,
            added,
            hero,
            hero_cover,
            hero_title,
            hero_artist,
            hero_meta,
            hero_play,
            hero_open,
            favorite_tile,
            favorite_count,
            stat_big,
            stat_caption,
            recent_tile,
            recent_title,
            recent_artist,
            bento,
            side,
            side_row,
            hero_text,
            hero_layout,
            featured: Rc::new(RefCell::new(None)),
        };
        view.connect_tabs();
        view
    }

    fn connect_tabs(&self) {
        let view = self.clone();
        self.library_tab.connect_clicked(move |_| {
            view.show_tab("library");
        });
        let view = self.clone();
        self.favorites_tab.connect_clicked(move |_| {
            view.show_tab("favorites");
        });
        let view = self.clone();
        self.recent_tab.connect_clicked(move |_| {
            view.show_tab("recent");
        });
        let view = self.clone();
        self.added_tab.connect_clicked(move |_| {
            view.show_tab("added");
        });
        let view = self.clone();
        self.favorite_tile.connect_clicked(move |_| {
            view.show_tab("favorites");
        });
        let view = self.clone();
        self.recent_tile.connect_clicked(move |_| {
            view.show_tab("recent");
        });
    }

    pub fn show_tab(&self, id: &str) {
        let id = match id {
            "favorites" => "favorites",
            "recent" => "recent",
            "added" => "added",
            _ => "library",
        };
        self.library_tab.set_active(id == "library");
        self.favorites_tab.set_active(id == "favorites");
        self.recent_tab.set_active(id == "recent");
        self.added_tab.set_active(id == "added");
        self.stack.set_visible_child_name(id);
    }

    pub fn active_tab(&self) -> String {
        self.stack
            .visible_child_name()
            .map(|name| name.to_string())
            .unwrap_or_else(|| "library".into())
    }

    /// Updates the Bento hero for the currently featured album.
    pub fn set_featured(&self, album: Option<&Album>, track_count: i64) {
        match album {
            Some(album) => {
                self.hero_title.set_text(&album.name);
                self.hero_artist.set_text(&album.artist);
                let count = count_label(track_count.max(album.track_count), "track", "tracks");
                self.hero_meta
                    .set_text(&format!("{} · {count}", album.artist));
                let seed = widgets::album_seed(&album.name, &album.artist);
                self.hero_cover.set_seed(&seed);
                self.hero_cover.set_artwork(album.artwork_path.as_deref());
                widgets::apply_palette_class(&self.hero, &seed);
                self.hero_play
                    .set_sensitive(track_count > 0 || album.track_count > 0);
                self.hero_open.set_sensitive(true);
                widgets::set_accessible(
                    &self.hero,
                    &format!("Featured album: {} by {}", album.name, album.artist),
                    None,
                );
                *self.featured.borrow_mut() = Some(album.clone());
            }
            None => {
                self.hero_title.set_text("Your library");
                self.hero_artist.set_text("Add music to get started");
                self.hero_meta
                    .set_text("Scans folders in place and never moves your files");
                self.hero_cover.set_seed("hedaya-featured");
                self.hero_cover.set_artwork(None);
                widgets::apply_palette_class(&self.hero, "hedaya-featured");
                self.hero_play.set_sensitive(false);
                self.hero_open.set_sensitive(false);
                widgets::set_accessible(&self.hero, "Your library", None);
                *self.featured.borrow_mut() = None;
            }
        }
    }

    pub fn featured_album(&self) -> Option<Album> {
        self.featured.borrow().clone()
    }

    pub fn set_stats(&self, tracks: i64, albums: i64, artists: i64) {
        self.stat_big
            .set_text(&count_label(tracks, "track", "tracks"));
        self.stat_caption.set_text(&format!(
            "{} · {}",
            count_label(albums, "album", "albums"),
            count_label(artists, "artist", "artists")
        ));
    }

    pub fn set_favorite_count(&self, count: i64) {
        self.favorite_count
            .set_text(&count_label(count, "track", "tracks"));
    }

    pub fn set_recent_track(&self, track: Option<&Track>) {
        match track {
            Some(track) => {
                self.recent_title.set_text(track.display_title());
                self.recent_artist.set_text(&format!(
                    "{} · {}",
                    track.display_artist(),
                    track.display_album()
                ));
                widgets::set_accessible(
                    &self.recent_tile,
                    &format!(
                        "Open recently played tracks. Last played: {} by {}",
                        track.display_title(),
                        track.display_artist()
                    ),
                    None,
                );
            }
            None => {
                self.recent_title.set_text("Nothing played yet");
                self.recent_artist
                    .set_text("Start listening to see it here");
            }
        }
    }

    pub fn set_narrow(&self, narrow: bool) {
        self.bento.set_spacing(if narrow { 10 } else { 14 });
        if narrow {
            self.bento.set_orientation(gtk::Orientation::Vertical);
            self.side.set_size_request(-1, -1);
            self.side.set_orientation(gtk::Orientation::Horizontal);
            self.hero_cover.resize(96);
            self.hero_cover.widget.set_visible(true);
            self.hero_layout
                .set_orientation(gtk::Orientation::Horizontal);
            self.hero_layout.set_spacing(16);
        } else {
            self.bento.set_orientation(gtk::Orientation::Horizontal);
            self.side.set_size_request(280, -1);
            self.side.set_orientation(gtk::Orientation::Vertical);
            self.hero_cover.resize(132);
            self.hero_cover.widget.set_visible(true);
            self.hero_layout
                .set_orientation(gtk::Orientation::Horizontal);
            self.hero_layout.set_spacing(20);
        }
        let _ = (&self.hero_text, &self.hero, &self.side_row);
    }
}
