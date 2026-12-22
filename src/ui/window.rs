use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::audio::events::{EngineEvent, PlayerCommand};
use crate::audio::restore_position::{
    decide_seek, engine_can_seek, mpris_can_seek, pending_from_saved, persisted_position_ms,
    previous_action, restored_after_previous, PendingRestore, PreviousAction,
};
use crate::audio::PlaybackController;
use crate::config::{APP_ID, APP_NAME, POSITION_POLL_MS};
use crate::database::favorites;
use crate::database::history;
use crate::database::playlists;
use crate::database::tracks::{self, TrackSort};
use crate::database::Database;
use crate::library::dnd::{
    classify_drop_paths, decode_drag_payload, encode_queue_index, encode_track_ids, DragPayload,
    DropKind,
};
use crate::library::scanner::{ScanProgress, Scanner};
use crate::library::search::search_all;
use crate::models::{Album, Artist, PlaybackState, RepeatMode, Track};
use crate::mpris::{start_mpris, MprisHandle, MprisSnapshot};
use crate::ui::album_view::AlbumView;
use crate::ui::artist_view::ArtistView;
use crate::ui::collection_view::CollectionView;
use crate::ui::folders_view::{FolderItem, FoldersView};
use crate::ui::library_view::{clear_selection, track_at_position, tracks_from_store, LibraryView};
use crate::ui::now_playing::QueueView;
use crate::ui::playback_bar::PlaybackBar;
use crate::ui::playlist_view::PlaylistView;
use crate::ui::search_view::SearchView;
use crate::ui::shortcuts::{resolve_shortcut, ShortcutAction, ShortcutInput};
use crate::ui::sidebar::{wrap_sidebar, Sidebar};

struct AppState {
    db: Database,
    playback: PlaybackController,
    scanner: Scanner,
    mpris: Option<MprisHandle>,
    library_tracks: Vec<Track>,
    current_playlist: Option<i64>,
    seeking: bool,
    pending_restore: PendingRestore,
    search_section: String,
}

struct Widgets {
    window: adw::ApplicationWindow,
    toast: adw::ToastOverlay,
    split: adw::OverlaySplitView,
    stack: gtk::Stack,
    sidebar: Sidebar,
    global_search: gtk::SearchEntry,
    library: LibraryView,
    favorites: CollectionView,
    recent: CollectionView,
    added: CollectionView,
    albums: AlbumView,
    artists: ArtistView,
    playlists: PlaylistView,
    queue: QueueView,
    folders: FoldersView,
    search: SearchView,
    bar: PlaybackBar,
    scan_label: gtk::Label,
    scan_progress: gtk::ProgressBar,
    cancel_scan: gtk::Button,
}

pub fn run_application() -> anyhow::Result<()> {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::FLAGS_NONE)
        .build();

    app.connect_startup(|_| {
        adw::init().ok();
        load_css();
    });

    app.connect_activate(|app| {
        if let Some(window) = app.active_window() {
            window.present();
            return;
        }
        if let Err(err) = build_window(app) {
            tracing::error!("failed to create Hedaya window: {err:#}");
            show_startup_error(app, &err);
        }
    });

    let status = app.run();
    if status != glib::ExitCode::SUCCESS {
        anyhow::bail!("application exited with status {status:?}");
    }
    Ok(())
}

fn load_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(
        "
        .playback-bar { padding: 8px 12px; }
        .artwork { border-radius: 8px; }
        .album-card { padding: 4px; }
        .track-row { min-height: 48px; }
        .navigation-sidebar row { min-height: 36px; }
        ",
    );
    if let Some(display) = gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn build_window(app: &adw::Application) -> anyhow::Result<()> {
    let db = Database::open_default()?;
    let (event_tx, event_rx) = async_channel::unbounded();
    let playback = PlaybackController::new(db.clone(), event_tx)?;
    let scanner = Scanner::new(db.clone());

    let (cmd_tx, cmd_rx) = async_channel::unbounded();
    let mpris = match start_mpris(cmd_tx.clone()) {
        Ok(handle) => Some(handle),
        Err(err) => {
            tracing::warn!("MPRIS failed to start: {err}");
            None
        }
    };

    let state = Rc::new(RefCell::new(AppState {
        db,
        playback,
        scanner,
        mpris,
        library_tracks: Vec::new(),
        current_playlist: None,
        seeking: false,
        pending_restore: PendingRestore::none(),
        search_section: "library".into(),
    }));

    restore_settings(&state);

    let widgets = Rc::new(build_widgets(app));
    connect_ui(&widgets, &state, cmd_tx);
    refresh_all(&widgets, &state);
    restore_window(&widgets, &state);
    maybe_first_run(&widgets, &state);
    push_mpris(&state);

    let widgets_events = widgets.clone();
    let state_events = state.clone();
    glib::spawn_future_local(async move {
        while let Ok(event) = event_rx.recv().await {
            handle_engine_event(&widgets_events, &state_events, event);
        }
    });

    let widgets_cmd = widgets.clone();
    let state_cmd = state.clone();
    glib::spawn_future_local(async move {
        while let Ok(cmd) = cmd_rx.recv().await {
            handle_command(&widgets_cmd, &state_cmd, cmd);
        }
    });

    let widgets_poll = widgets.clone();
    let state_poll = state.clone();
    glib::timeout_add_local(Duration::from_millis(POSITION_POLL_MS as u64), move || {
        let (active, errored) = {
            let mut st = state_poll.borrow_mut();
            st.playback.poll();
            let state = st.playback.state();
            (
                matches!(state, PlaybackState::Playing | PlaybackState::Loading),
                state == PlaybackState::Error,
            )
        };
        if active {
            apply_restored_position(&state_poll);
            sync_playback_ui(&widgets_poll, &state_poll);
        } else if errored {
            sync_playback_ui(&widgets_poll, &state_poll);
        }
        glib::ControlFlow::Continue
    });

    widgets.window.present();
    Ok(())
}

fn build_widgets(app: &adw::Application) -> Widgets {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .default_width(1180)
        .default_height(760)
        .build();
    window.set_icon_name(Some(APP_ID));

    let sidebar = Sidebar::new();
    let library = LibraryView::new();
    let favorites = CollectionView::new(
        "starred-symbolic",
        "No favorites",
        "Mark tracks as favorites to find them here quickly.",
        "Play Favorites",
        "Add Favorites to Queue",
        "Clear Selection",
        false,
    );
    let recent = CollectionView::new(
        "document-open-recent-symbolic",
        "No recently played tracks",
        "Tracks you play will appear here with the time they were last played.",
        "Play Recent",
        "Add Recent to Queue",
        "Clear History",
        true,
    );
    let added = CollectionView::new(
        "list-add-symbolic",
        "Nothing recently added",
        "Newly indexed tracks appear here, newest first.",
        "Play Recent Adds",
        "Add to Queue",
        "Clear Selection",
        true,
    );
    let albums = AlbumView::new();
    let artists = ArtistView::new();
    let playlists = PlaylistView::new();
    let queue = QueueView::new();
    let folders = FoldersView::new();
    let search = SearchView::new();
    let bar = PlaybackBar::new();

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.add_named(&library.widget, Some("library"));
    stack.add_named(&favorites.widget, Some("favorites"));
    stack.add_named(&recent.widget, Some("recent"));
    stack.add_named(&added.widget, Some("added"));
    stack.add_named(&albums.widget, Some("albums"));
    stack.add_named(&artists.widget, Some("artists"));
    stack.add_named(&playlists.widget, Some("playlists"));
    stack.add_named(&queue.widget, Some("queue"));
    stack.add_named(&folders.widget, Some("folders"));
    stack.add_named(&search.widget, Some("search"));
    stack.set_visible_child_name("library");

    let add_folder = gtk::Button::from_icon_name("folder-new-symbolic");
    add_folder.set_tooltip_text(Some("Add music folder"));
    add_folder.set_widget_name("add-folder");
    let rescan = gtk::Button::from_icon_name("view-refresh-symbolic");
    rescan.set_tooltip_text(Some("Rescan library"));
    rescan.set_widget_name("rescan");
    let toggle_sidebar = gtk::Button::from_icon_name("sidebar-show-symbolic");
    toggle_sidebar.set_tooltip_text(Some("Toggle sidebar"));
    toggle_sidebar.set_widget_name("toggle-sidebar");

    let global_search = gtk::SearchEntry::new();
    global_search.set_placeholder_text(Some("Search music"));
    global_search.set_tooltip_text(Some(
        "Search tracks, albums, artists, and playlists (Ctrl+F)",
    ));
    global_search.set_hexpand(true);
    global_search.set_widget_name("global-search");
    global_search.set_width_chars(28);

    let menu = gio::Menu::new();
    menu.append(Some("Focus Search"), Some("win.focus-search"));
    menu.append(Some("New Playlist"), Some("win.new-playlist"));
    menu.append(Some("Play/Pause (Space)"), Some("win.play-pause"));
    menu.append(Some("Quit"), Some("win.quit"));
    let menu_button = gtk::MenuButton::new();
    menu_button.set_icon_name("open-menu-symbolic");
    menu_button.set_tooltip_text(Some("Main menu"));
    menu_button.set_menu_model(Some(&menu));

    let header = adw::HeaderBar::new();
    header.pack_start(&toggle_sidebar);
    header.set_title_widget(Some(&global_search));
    header.pack_end(&menu_button);
    header.pack_end(&add_folder);
    header.pack_end(&rescan);

    let scan_label = gtk::Label::new(Some(""));
    scan_label.set_xalign(0.0);
    scan_label.add_css_class("dim-label");
    scan_label.set_hexpand(true);
    scan_label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    let scan_progress = gtk::ProgressBar::new();
    scan_progress.set_hexpand(true);
    let cancel_scan = gtk::Button::with_label("Cancel");
    cancel_scan.set_tooltip_text(Some("Cancel the current scan"));
    let scan_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    scan_box.set_margin_start(12);
    scan_box.set_margin_end(12);
    scan_box.set_margin_top(6);
    scan_box.append(&scan_progress);
    scan_box.append(&scan_label);
    scan_box.append(&cancel_scan);
    scan_box.set_visible(false);
    scan_box.set_widget_name("scan-box");

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&scan_box);
    content.append(&stack);

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&content));
    toolbar.add_bottom_bar(&bar.widget);

    let split = adw::OverlaySplitView::new();
    split.set_sidebar(Some(&wrap_sidebar(&sidebar)));
    split.set_content(Some(&toolbar));
    split.set_min_sidebar_width(210.0);
    split.set_max_sidebar_width(280.0);
    split.set_collapsed(false);

    let toast = adw::ToastOverlay::new();
    toast.set_child(Some(&split));
    window.set_content(Some(&toast));

    install_window_actions(&window);

    Widgets {
        window,
        toast,
        split,
        stack,
        sidebar,
        global_search,
        library,
        favorites,
        recent,
        added,
        albums,
        artists,
        playlists,
        queue,
        folders,
        search,
        bar,
        scan_label,
        scan_progress,
        cancel_scan,
    }
}

fn install_window_actions(window: &adw::ApplicationWindow) {
    let actions = [
        ("focus-search", "Focus Search"),
        ("new-playlist", "New Playlist"),
        ("play-pause", "Play/Pause"),
        ("quit", "Quit"),
    ];
    for (name, _) in actions {
        let action = gio::SimpleAction::new(name, None);
        window.add_action(&action);
    }
    if let Some(app) = window.application() {
        app.set_accels_for_action("win.focus-search", &["<Control>f"]);
        app.set_accels_for_action("win.new-playlist", &["<Control>n"]);
        app.set_accels_for_action("win.quit", &["<Control>q"]);
    }
}

fn connect_ui(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    cmd_tx: async_channel::Sender<PlayerCommand>,
) {
    let widgets_clone = widgets.clone();
    let state_clone = state.clone();
    widgets.sidebar.list.connect_row_selected(move |_, row| {
        if let Some(row) = row {
            let id = row.widget_name();
            if widgets_clone.global_search.text().is_empty() {
                widgets_clone.stack.set_visible_child_name(&id);
            }
            if id == "albums" {
                widgets_clone.albums.show_browse();
            }
            if id == "artists" {
                widgets_clone.artists.show_browse();
            }
            if id == "playlists" {
                widgets_clone.playlists.show_browse();
            }
            refresh_section(&widgets_clone, &state_clone, &id);
        }
    });

    if let Some(btn) = find_named_button(&widgets.window.clone().upcast(), "toggle-sidebar") {
        let split = widgets.split.clone();
        btn.connect_clicked(move |_| {
            split.set_show_sidebar(!split.shows_sidebar());
        });
    }

    if let Some(btn) = find_named_button(&widgets.window.clone().upcast(), "add-folder") {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| pick_folder(&widgets_c, &state_c));
    }

    if let Some(btn) = find_named_button(&widgets.window.clone().upcast(), "rescan") {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| rescan_all(&widgets_c, &state_c));
    }

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.cancel_scan.connect_clicked(move |_| {
            state_c.borrow().scanner.request_cancel();
            widgets_c
                .toast
                .add_toast(adw::Toast::new("Cancelling scan…"));
        });
    }

    connect_debounced_search(&widgets.library.search, widgets, state, refresh_library);
    connect_debounced_search(&widgets.albums.search, widgets, state, refresh_albums);
    connect_debounced_search(&widgets.artists.search, widgets, state, refresh_artists);
    connect_global_search(widgets, state);

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.sort.connect_selected_notify(move |_| {
            refresh_library(&widgets_c, &state_c);
        });
    }

    connect_track_list(
        widgets,
        state,
        &widgets.library.list,
        TrackListKind::Library,
    );
    connect_track_list(
        widgets,
        state,
        &widgets.favorites.list,
        TrackListKind::Favorites,
    );
    connect_track_list(widgets, state, &widgets.recent.list, TrackListKind::Recent);
    connect_track_list(widgets, state, &widgets.added.list, TrackListKind::Added);
    connect_track_list(
        widgets,
        state,
        &widgets.albums.detail_list,
        TrackListKind::Album,
    );
    connect_track_list(
        widgets,
        state,
        &widgets.artists.detail_list,
        TrackListKind::Artist,
    );
    connect_track_list(
        widgets,
        state,
        &widgets.playlists.detail_list,
        TrackListKind::Playlist,
    );
    connect_track_list(widgets, state, &widgets.queue.list, TrackListKind::Queue);
    connect_track_list(
        widgets,
        state,
        &widgets.search.track_list,
        TrackListKind::Search,
    );

    connect_library_buttons(widgets, state);
    connect_collection_buttons(widgets, state);
    connect_browse_views(widgets, state);
    connect_playlists(widgets, state);
    connect_queue(widgets, state);
    connect_folders(widgets, state);
    connect_playback_bar(widgets, state);
    connect_window_actions(widgets, state);
    connect_dnd(widgets, state);
    connect_shortcuts(widgets, state);

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.window.connect_close_request(move |window| {
            persist_state(window, &widgets_c, &state_c);
            glib::Propagation::Proceed
        });
    }

    let _ = cmd_tx;
}

fn connect_library_buttons(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    widgets.library.play_btn.connect_clicked(move |_| {
        play_tracks_now(
            &widgets_c,
            &state_c,
            widgets_c.library.selected_tracks(),
            None,
        );
    });
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    widgets.library.play_next_btn.connect_clicked(move |_| {
        play_next_tracks(&widgets_c, &state_c, widgets_c.library.selected_tracks());
    });
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    widgets.library.queue_btn.connect_clicked(move |_| {
        enqueue_tracks(&widgets_c, &state_c, widgets_c.library.selected_tracks());
    });
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    widgets.library.playlist_btn.connect_clicked(move |_| {
        add_tracks_to_playlist_dialog(&widgets_c, &state_c, widgets_c.library.selected_tracks());
    });
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    widgets.library.favorite_btn.connect_clicked(move |_| {
        toggle_favorites(&widgets_c, &state_c, widgets_c.library.selected_tracks());
    });
}

fn connect_collection_buttons(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.favorites.play_btn.connect_clicked(move |_| {
            let tracks = tracks_from_store(&widgets_c.favorites.store);
            play_tracks_now(&widgets_c, &state_c, tracks, None);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.favorites.queue_btn.connect_clicked(move |_| {
            enqueue_tracks(
                &widgets_c,
                &state_c,
                tracks_from_store(&widgets_c.favorites.store),
            );
        });
    }
    {
        let widgets_c = widgets.clone();
        widgets.favorites.extra_btn.connect_clicked(move |_| {
            clear_selection(&widgets_c.favorites.list);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.recent.play_btn.connect_clicked(move |_| {
            play_tracks_now(
                &widgets_c,
                &state_c,
                tracks_from_store(&widgets_c.recent.store),
                None,
            );
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.recent.queue_btn.connect_clicked(move |_| {
            enqueue_tracks(
                &widgets_c,
                &state_c,
                tracks_from_store(&widgets_c.recent.store),
            );
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.recent.extra_btn.connect_clicked(move |_| {
            confirm(
                &widgets_c,
                "Clear Playback History",
                "Clear recently played history? Your music files and library stay unchanged.",
                "Clear",
                {
                    let widgets_c = widgets_c.clone();
                    let state_c = state_c.clone();
                    move || {
                        let _ = db_call(&state_c, history::clear_history);
                        refresh_recent(&widgets_c, &state_c);
                        widgets_c
                            .toast
                            .add_toast(adw::Toast::new("Playback history cleared"));
                    }
                },
            );
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.recent.limit.connect_selected_notify(move |_| {
            let limit = widgets_c.recent.limit_value();
            let _ = db_call(&state_c, |conn| {
                tracks::set_state(conn, "recently_played_limit", &limit.to_string())
            });
            refresh_recent(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.added.play_btn.connect_clicked(move |_| {
            play_tracks_now(
                &widgets_c,
                &state_c,
                tracks_from_store(&widgets_c.added.store),
                None,
            );
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.added.queue_btn.connect_clicked(move |_| {
            enqueue_tracks(
                &widgets_c,
                &state_c,
                tracks_from_store(&widgets_c.added.store),
            );
        });
    }
    {
        let widgets_c = widgets.clone();
        widgets.added.extra_btn.connect_clicked(move |_| {
            clear_selection(&widgets_c.added.list);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.added.limit.connect_selected_notify(move |_| {
            let limit = widgets_c.added.limit_value();
            let _ = db_call(&state_c, |conn| {
                tracks::set_state(conn, "recently_added_limit", &limit.to_string())
            });
            refresh_added(&widgets_c, &state_c);
        });
    }
}

fn connect_browse_views(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.albums.grid.connect_activate(move |_, _| {
            open_selected_album(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        widgets.albums.back.connect_clicked(move |_| {
            widgets_c.albums.show_browse();
        });
    }
    if let Some(btn) = widgets.albums.play_album_button() {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            play_tracks_now(&widgets_c, &state_c, album_detail_tracks(&widgets_c), None);
        });
    }
    if let Some(btn) = widgets.albums.queue_album_button() {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            enqueue_tracks(&widgets_c, &state_c, album_detail_tracks(&widgets_c));
        });
    }
    attach_album_menu(widgets, state);

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.artists.list.connect_activate(move |_, _| {
            open_selected_artist(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        widgets.artists.back.connect_clicked(move |_| {
            widgets_c.artists.show_browse();
        });
    }
    if let Some(btn) = widgets.artists.play_artist_button() {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            play_tracks_now(&widgets_c, &state_c, artist_detail_tracks(&widgets_c), None);
        });
    }
    if let Some(btn) = widgets.artists.queue_artist_button() {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            enqueue_tracks(&widgets_c, &state_c, artist_detail_tracks(&widgets_c));
        });
    }
    attach_artist_menu(widgets, state);

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.search.match_list.connect_activate(move |_, _| {
            open_search_match(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.search.clear_button.connect_clicked(move |_| {
            clear_global_search(&widgets_c, &state_c);
        });
    }
}

fn connect_playlists(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.new_button.connect_clicked(move |_| {
            prompt_new_playlist(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.list.connect_activate(move |_, _| {
            open_selected_playlist(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        widgets.playlists.back.connect_clicked(move |_| {
            widgets_c.playlists.show_browse();
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.play_button.connect_clicked(move |_| {
            if let Some(id) = state_c.borrow().current_playlist {
                match db_call(&state_c, |conn| playlists::playlist_tracks(conn, id)) {
                    Ok(tracks) => play_tracks_now(&widgets_c, &state_c, tracks, None),
                    Err(err) => show_error(&widgets_c, &err.to_string()),
                }
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets
            .playlists
            .add_queue_button
            .connect_clicked(move |_| {
                if let Some(id) = state_c.borrow().current_playlist {
                    match db_call(&state_c, |conn| playlists::playlist_tracks(conn, id)) {
                        Ok(tracks) => enqueue_tracks(&widgets_c, &state_c, tracks),
                        Err(err) => show_error(&widgets_c, &err.to_string()),
                    }
                }
            });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.rename_button.connect_clicked(move |_| {
            rename_current_playlist(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.delete_button.connect_clicked(move |_| {
            delete_current_playlist(&widgets_c, &state_c);
        });
    }
    if let Some(btn) = widgets.playlists.action_button("remove-track") {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            remove_selected_playlist_tracks(&widgets_c, &state_c);
        });
    }
    if let Some(btn) = widgets.playlists.action_button("move-up") {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| move_playlist_track(&widgets_c, &state_c, -1));
    }
    if let Some(btn) = widgets.playlists.action_button("move-down") {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| move_playlist_track(&widgets_c, &state_c, 1));
    }
    attach_playlist_menu(widgets, state);
}

fn connect_queue(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.clear.connect_clicked(move |_| {
            state_c.borrow_mut().playback.clear_queue();
            reconcile_pending_restore(&state_c);
            refresh_queue(&widgets_c, &state_c);
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.remove.connect_clicked(move |_| {
            let mut indices = widgets_c.queue.selected_indices();
            indices.sort_unstable();
            indices.reverse();
            for index in indices {
                state_c
                    .borrow_mut()
                    .playback
                    .remove_queue_index(index as usize);
            }
            reconcile_pending_restore(&state_c);
            refresh_queue(&widgets_c, &state_c);
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.up.connect_clicked(move |_| {
            if let Some(index) = widgets_c.queue.selected_index() {
                if index > 0 {
                    state_c
                        .borrow_mut()
                        .playback
                        .move_queue_item(index as usize, index as usize - 1);
                    refresh_queue(&widgets_c, &state_c);
                }
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.down.connect_clicked(move |_| {
            if let Some(index) = widgets_c.queue.selected_index() {
                let len = state_c.borrow().playback.queue.len();
                if (index as usize) + 1 < len {
                    state_c
                        .borrow_mut()
                        .playback
                        .move_queue_item(index as usize, index as usize + 1);
                    refresh_queue(&widgets_c, &state_c);
                }
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.shuffle.connect_clicked(move |_| {
            let enabled = state_c.borrow_mut().playback.toggle_shuffle();
            widgets_c.bar.shuffle.set_active(enabled);
            refresh_queue(&widgets_c, &state_c);
        });
    }
}

fn connect_folders(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.folders.add_button.connect_clicked(move |_| {
            pick_folder(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.folders.rescan_button.connect_clicked(move |_| {
            if let Some(folder) = widgets_c.folders.selected_folder() {
                start_scan(&widgets_c, &state_c, PathBuf::from(folder.path));
            } else {
                rescan_all(&widgets_c, &state_c);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.folders.remove_button.connect_clicked(move |_| {
            let Some(folder) = widgets_c.folders.selected_folder() else {
                widgets_c
                    .toast
                    .add_toast(adw::Toast::new("Select a folder first"));
                return;
            };
            confirm(
                &widgets_c,
                "Remove Folder from Library",
                &format!(
                    "Stop scanning “{}”? Indexed tracks from this folder will leave the library. The folder and music files stay on disk.",
                    folder.path
                ),
                "Remove",
                {
                    let widgets_c = widgets_c.clone();
                    let state_c = state_c.clone();
                    let path = folder.path.clone();
                    move || {
                        match db_call(&state_c, |conn| tracks::remove_folder_from_library(conn, &path))
                        {
                            Ok(removed) => {
                                widgets_c.toast.add_toast(adw::Toast::new(&format!(
                                    "Folder removed from library scanning. {} left the library. Files were not deleted.",
                                    crate::utils::text::count_label(
                                        removed as i64,
                                        "track",
                                        "tracks"
                                    )
                                )));
                                state_c.borrow_mut().playback.drop_missing_tracks();
                                reconcile_pending_restore(&state_c);
                                refresh_all(&widgets_c, &state_c);
                                sync_playback_ui(&widgets_c, &state_c);
                            }
                            Err(err) => show_error(&widgets_c, &err.to_string()),
                        }
                    }
                },
            );
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.folders.restore_button.connect_clicked(move |_| {
            match db_call(&state_c, tracks::restore_exclusions) {
                Ok(count) => {
                    widgets_c.toast.add_toast(adw::Toast::new(&format!(
                        "Restored {} for the next scan",
                        crate::utils::text::count_label(
                            count as i64,
                            "removed track",
                            "removed tracks"
                        )
                    )));
                    rescan_all(&widgets_c, &state_c);
                }
                Err(err) => show_error(&widgets_c, &err.to_string()),
            }
        });
    }
}

fn connect_playback_bar(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.bar.play.connect_clicked(move |_| {
            if let Err(err) = state_c.borrow_mut().playback.play_pause() {
                show_error(&widgets_c, &err.to_string());
            }
            apply_restored_position(&state_c);
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.bar.next.connect_clicked(move |_| {
            let _ = state_c.borrow_mut().playback.next_track();
            reconcile_pending_restore(&state_c);
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.bar.prev.connect_clicked(move |_| {
            handle_previous(&state_c);
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let state_c = state.clone();
        let widgets_c = widgets.clone();
        widgets.bar.seek.connect_change_value(move |_, _, value| {
            state_c.borrow_mut().seeking = true;
            let position = value.max(0.0) as u64;
            request_seek(&state_c, position);
            state_c.borrow_mut().seeking = false;
            sync_playback_ui(&widgets_c, &state_c);
            glib::Propagation::Proceed
        });
    }
    {
        let state_c = state.clone();
        widgets.bar.volume.connect_value_changed(move |scale| {
            state_c.borrow_mut().playback.set_volume(scale.value());
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.bar.shuffle.connect_toggled(move |btn| {
            state_c.borrow_mut().playback.set_shuffle(btn.is_active());
            refresh_queue(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.bar.repeat.connect_clicked(move |_| {
            let mode = state_c.borrow_mut().playback.cycle_repeat();
            widgets_c.bar.set_repeat(mode);
        });
    }
}

fn connect_window_actions(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    if let Some(action) = widgets
        .window
        .lookup_action("focus-search")
        .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
    {
        let search = widgets.global_search.clone();
        action.connect_activate(move |_, _| {
            let _ = search.grab_focus();
        });
    }
    if let Some(action) = widgets
        .window
        .lookup_action("new-playlist")
        .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        action.connect_activate(move |_, _| {
            prompt_new_playlist(&widgets_c, &state_c);
        });
    }
    if let Some(action) = widgets
        .window
        .lookup_action("play-pause")
        .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        action.connect_activate(move |_, _| {
            if text_input_focused(&widgets_c.window) {
                return;
            }
            let _ = state_c.borrow_mut().playback.play_pause();
            apply_restored_position(&state_c);
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    if let Some(action) = widgets
        .window
        .lookup_action("quit")
        .and_then(|action| action.downcast::<gio::SimpleAction>().ok())
    {
        let window = widgets.window.clone();
        action.connect_activate(move |_, _| {
            window.close();
        });
    }
}

fn connect_shortcuts(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    key.connect_key_pressed(move |_, key, _, modifier| {
        let key_name = key.name().map(|name| name.to_string()).unwrap_or_default();
        let input = ShortcutInput {
            key: &key_name,
            ctrl: modifier.contains(gdk::ModifierType::CONTROL_MASK),
            alt: modifier.contains(gdk::ModifierType::ALT_MASK),
            shift: modifier.contains(gdk::ModifierType::SHIFT_MASK),
            text_focused: text_input_focused(&widgets_c.window),
        };
        let Some(action) = resolve_shortcut(input) else {
            return glib::Propagation::Proceed;
        };
        match action {
            ShortcutAction::PlayPause => {
                let _ = state_c.borrow_mut().playback.play_pause();
                apply_restored_position(&state_c);
                sync_playback_ui(&widgets_c, &state_c);
            }
            // Ctrl+F, Ctrl+N, and Ctrl+Q are window actions so the menu accelerators
            // stay in sync and the key is handled once.
            ShortcutAction::FocusSearch | ShortcutAction::NewPlaylist | ShortcutAction::Quit => {
                return glib::Propagation::Proceed;
            }
            ShortcutAction::Next => {
                let _ = state_c.borrow_mut().playback.next_track();
                reconcile_pending_restore(&state_c);
                sync_playback_ui(&widgets_c, &state_c);
            }
            ShortcutAction::Previous => {
                handle_previous(&state_c);
                sync_playback_ui(&widgets_c, &state_c);
            }
            ShortcutAction::VolumeUp => adjust_volume(&widgets_c, &state_c, 0.05),
            ShortcutAction::VolumeDown => adjust_volume(&widgets_c, &state_c, -0.05),
            ShortcutAction::Escape => handle_escape(&widgets_c, &state_c),
        }
        glib::Propagation::Stop
    });
    widgets.window.add_controller(key);
}

fn connect_global_search(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    widgets.global_search.connect_search_changed(move |entry| {
        if let Some(id) = pending.borrow_mut().take() {
            id.remove();
        }
        let query = entry.text().to_string();
        if query.trim().is_empty() {
            clear_global_search(&widgets_c, &state_c);
            return;
        }
        let widgets_c = widgets_c.clone();
        let state_c = state_c.clone();
        let pending_c = pending.clone();
        let id = glib::timeout_add_local(Duration::from_millis(220), move || {
            *pending_c.borrow_mut() = None;
            run_global_search(&widgets_c, &state_c);
            glib::ControlFlow::Break
        });
        *pending.borrow_mut() = Some(id);
    });
}

fn connect_debounced_search(
    entry: &gtk::SearchEntry,
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    refresh: fn(&Widgets, &Rc<RefCell<AppState>>),
) {
    let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    entry.connect_search_changed(move |_| {
        if let Some(id) = pending.borrow_mut().take() {
            id.remove();
        }
        let widgets_c = widgets_c.clone();
        let state_c = state_c.clone();
        let pending_c = pending.clone();
        let id = glib::timeout_add_local(Duration::from_millis(220), move || {
            *pending_c.borrow_mut() = None;
            refresh(&widgets_c, &state_c);
            glib::ControlFlow::Break
        });
        *pending.borrow_mut() = Some(id);
    });
}

#[derive(Clone, Copy)]
enum TrackListKind {
    Library,
    Favorites,
    Recent,
    Added,
    Album,
    Artist,
    Playlist,
    Queue,
    Search,
}

fn connect_track_list(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    list: &gtk::ListView,
    kind: TrackListKind,
) {
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        list.connect_activate(move |list, position| {
            let tracks = tracks_for_kind(&widgets_c, &state_c, kind);
            if let Some(track) = track_at_position(list, position) {
                play_tracks_now(&widgets_c, &state_c, tracks, Some(track.id));
            }
        });
    }

    let gesture = gtk::GestureClick::new();
    gesture.set_button(gdk::BUTTON_SECONDARY);
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        let list_c = list.clone();
        gesture.connect_pressed(move |_, _, x, y| {
            let tracks = tracks_for_menu(&widgets_c, &state_c, kind, &list_c, x, y);
            if tracks.is_empty() {
                return;
            }
            show_track_menu(&widgets_c, &state_c, &list_c, x, y, tracks, kind);
        });
    }
    list.add_controller(gesture);

    let drag = gtk::DragSource::new();
    drag.set_actions(gdk::DragAction::COPY | gdk::DragAction::MOVE);
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        let list_c = list.clone();
        drag.connect_prepare(move |_, x, y| {
            let payload = if matches!(kind, TrackListKind::Queue) {
                position_at(list_c.upcast_ref(), x, y).map(encode_queue_index_u32)
            } else {
                let tracks = tracks_for_menu(&widgets_c, &state_c, kind, &list_c, x, y);
                if tracks.is_empty() {
                    None
                } else {
                    Some(encode_track_ids(
                        &tracks.iter().map(|track| track.id).collect::<Vec<_>>(),
                    ))
                }
            }?;
            Some(gdk::ContentProvider::for_value(&payload.to_value()))
        });
    }
    list.add_controller(drag);
}

fn encode_queue_index_u32(index: u32) -> String {
    encode_queue_index(index as usize)
}

fn connect_dnd(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let file_drop = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        file_drop.connect_drop(move |_, value, _, _| {
            let Ok(files) = value.get::<gdk::FileList>() else {
                return false;
            };
            let paths: Vec<PathBuf> = files
                .files()
                .into_iter()
                .filter_map(|file| file.path())
                .collect();
            handle_dropped_paths(&widgets_c, &state_c, paths);
            true
        });
    }
    widgets.window.add_controller(file_drop);

    let playlist_drop = gtk::DropTarget::new(glib::Type::STRING, gdk::DragAction::COPY);
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        playlist_drop.connect_drop(move |target, value, x, y| {
            let Ok(payload) = value.get::<String>() else {
                return false;
            };
            let Some(DragPayload::Tracks(ids)) = decode_drag_payload(&payload) else {
                return false;
            };
            let playlist_id = if widgets_c.playlists.widget.visible_child_name().as_deref()
                == Some("detail")
            {
                state_c.borrow().current_playlist
            } else {
                target
                    .widget()
                    .and_then(|source| {
                        translated_position(&source, widgets_c.playlists.list.upcast_ref(), x, y)
                    })
                    .and_then(|(list_x, list_y)| {
                        position_at(widgets_c.playlists.list.upcast_ref(), list_x, list_y)
                    })
                    .and_then(|pos| widgets_c.playlists.playlist_at(pos))
                    .map(|playlist| playlist.id)
            };
            let Some(playlist_id) = playlist_id else {
                widgets_c
                    .toast
                    .add_toast(adw::Toast::new("Drop tracks onto a playlist"));
                return false;
            };
            match db_call(&state_c, |conn| {
                playlists::add_tracks(conn, playlist_id, &ids)
            }) {
                Ok(added) => {
                    widgets_c.toast.add_toast(adw::Toast::new(&format!(
                        "Added {} to playlist",
                        crate::utils::text::count_label(added as i64, "track", "tracks")
                    )));
                    refresh_playlists(&widgets_c, &state_c);
                    if state_c.borrow().current_playlist == Some(playlist_id) {
                        open_playlist_id(&widgets_c, &state_c, playlist_id);
                    }
                    true
                }
                Err(err) => {
                    show_error(&widgets_c, &err.to_string());
                    false
                }
            }
        });
    }
    widgets.playlists.widget.add_controller(playlist_drop);

    let queue_drop = gtk::DropTarget::new(
        glib::Type::STRING,
        gdk::DragAction::COPY | gdk::DragAction::MOVE,
    );
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        queue_drop.connect_drop(move |target, value, x, y| {
            let Ok(payload) = value.get::<String>() else {
                return false;
            };
            match decode_drag_payload(&payload) {
                Some(DragPayload::QueueIndex(from)) => {
                    let len = state_c.borrow().playback.queue.len();
                    if len == 0 || from >= len {
                        return false;
                    }
                    let Some(to) = target.widget().and_then(|source| {
                        queue_drop_index(&source, widgets_c.queue.list.upcast_ref(), x, y, len)
                    }) else {
                        return false;
                    };
                    if from != to {
                        state_c.borrow_mut().playback.move_queue_item(from, to);
                        refresh_queue(&widgets_c, &state_c);
                    }
                    true
                }
                Some(DragPayload::Tracks(ids)) => {
                    match db_call(&state_c, |conn| tracks::tracks_by_ids(conn, &ids)) {
                        Ok(found) => {
                            enqueue_tracks(&widgets_c, &state_c, found);
                            true
                        }
                        Err(err) => {
                            show_error(&widgets_c, &err.to_string());
                            false
                        }
                    }
                }
                None => false,
            }
        });
    }
    widgets.queue.widget.add_controller(queue_drop);
}

fn tracks_for_kind(
    widgets: &Widgets,
    state: &Rc<RefCell<AppState>>,
    kind: TrackListKind,
) -> Vec<Track> {
    match kind {
        TrackListKind::Library => {
            if widgets.library.search.text().trim().is_empty() {
                state.borrow().library_tracks.clone()
            } else {
                tracks_from_store(&widgets.library.store)
            }
        }
        TrackListKind::Favorites => tracks_from_store(&widgets.favorites.store),
        TrackListKind::Recent => tracks_from_store(&widgets.recent.store),
        TrackListKind::Added => tracks_from_store(&widgets.added.store),
        TrackListKind::Album => album_detail_tracks(widgets),
        TrackListKind::Artist => artist_detail_tracks(widgets),
        TrackListKind::Playlist => playlist_detail_tracks(widgets),
        TrackListKind::Queue => state.borrow().playback.queue.playback_tracks(),
        TrackListKind::Search => tracks_from_store(&widgets.search.track_store),
    }
}

fn tracks_for_menu(
    widgets: &Widgets,
    state: &Rc<RefCell<AppState>>,
    kind: TrackListKind,
    list: &gtk::ListView,
    x: f64,
    y: f64,
) -> Vec<Track> {
    let selected = crate::ui::library_view::selected_tracks(list);
    if let Some(position) = position_at(list.upcast_ref(), x, y) {
        if let Some(track) = track_at_position(list, position) {
            if selected.iter().any(|item| item.id == track.id) && selected.len() > 1 {
                return selected;
            }
            if let Some(model) = list.model() {
                model.select_item(position, true);
            }
            return vec![track];
        }
    }
    if !selected.is_empty() {
        return selected;
    }
    let _ = (widgets, state, kind);
    Vec::new()
}

fn show_track_menu(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    parent: &gtk::ListView,
    x: f64,
    y: f64,
    tracks: Vec<Track>,
    kind: TrackListKind,
) {
    let popover = gtk::Popover::new();
    popover.set_parent(parent);
    popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
    popover.set_has_arrow(true);
    let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let all_favorite = tracks.iter().all(|track| track.favorite);

    add_menu_item(&menu, &popover, "Play", {
        let widgets = widgets.clone();
        let state = state.clone();
        let tracks = tracks.clone();
        move || {
            let start = tracks.first().map(|track| track.id);
            play_tracks_now(&widgets, &state, tracks.clone(), start);
        }
    });
    add_menu_item(&menu, &popover, "Play Next", {
        let widgets = widgets.clone();
        let state = state.clone();
        let tracks = tracks.clone();
        move || play_next_tracks(&widgets, &state, tracks.clone())
    });
    add_menu_item(&menu, &popover, "Add to Queue", {
        let widgets = widgets.clone();
        let state = state.clone();
        let tracks = tracks.clone();
        move || enqueue_tracks(&widgets, &state, tracks.clone())
    });
    add_menu_item(&menu, &popover, "Add to Playlist", {
        let widgets = widgets.clone();
        let state = state.clone();
        let tracks = tracks.clone();
        move || add_tracks_to_playlist_dialog(&widgets, &state, tracks.clone())
    });
    add_menu_item(
        &menu,
        &popover,
        if all_favorite {
            "Remove from Favorites"
        } else {
            "Add to Favorites"
        },
        {
            let widgets = widgets.clone();
            let state = state.clone();
            let tracks = tracks.clone();
            move || set_favorite_tracks(&widgets, &state, tracks.clone(), !all_favorite)
        },
    );
    if tracks.len() == 1 {
        let track = tracks[0].clone();
        add_menu_item(&menu, &popover, "View Album", {
            let widgets = widgets.clone();
            let state = state.clone();
            let track = track.clone();
            move || open_album_for_track(&widgets, &state, &track)
        });
        add_menu_item(&menu, &popover, "View Artist", {
            let widgets = widgets.clone();
            let state = state.clone();
            let track = track.clone();
            move || open_artist_for_track(&widgets, &state, &track)
        });
    }
    if matches!(kind, TrackListKind::Playlist) {
        add_menu_item(&menu, &popover, "Remove from Playlist", {
            let widgets = widgets.clone();
            let state = state.clone();
            move || remove_selected_playlist_tracks(&widgets, &state)
        });
    }
    if matches!(kind, TrackListKind::Queue) {
        add_menu_item(&menu, &popover, "Remove from Queue", {
            let widgets = widgets.clone();
            let state = state.clone();
            move || {
                let mut indices = widgets.queue.selected_indices();
                indices.sort_unstable();
                indices.reverse();
                for index in indices {
                    state
                        .borrow_mut()
                        .playback
                        .remove_queue_index(index as usize);
                }
                reconcile_pending_restore(&state);
                refresh_queue(&widgets, &state);
                sync_playback_ui(&widgets, &state);
            }
        });
    } else {
        add_menu_item(&menu, &popover, "Remove from Library", {
            let widgets = widgets.clone();
            let state = state.clone();
            let tracks = tracks.clone();
            move || confirm_remove_tracks(&widgets, &state, tracks.clone())
        });
    }

    popover.set_child(Some(&menu));
    present_popover(&popover);
}

fn present_popover(popover: &gtk::Popover) {
    let popover_c = popover.clone();
    popover.connect_closed(move |_| {
        if popover_c.parent().is_some() {
            popover_c.unparent();
        }
    });
    popover.popup();
}

fn add_menu_item<F>(menu: &gtk::Box, popover: &gtk::Popover, label: &str, action: F)
where
    F: Fn() + 'static,
{
    let button = gtk::Button::with_label(label);
    button.add_css_class("flat");
    button.set_halign(gtk::Align::Fill);
    let popover = popover.clone();
    button.connect_clicked(move |_| {
        popover.popdown();
        action();
    });
    menu.append(&button);
}

fn attach_album_menu(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(gdk::BUTTON_SECONDARY);
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    gesture.connect_pressed(move |_, _, x, y| {
        let Some(position) = position_at(widgets_c.albums.grid.upcast_ref(), x, y) else {
            return;
        };
        let Some(album) = widgets_c.albums.album_at(position) else {
            return;
        };
        let popover = gtk::Popover::new();
        popover.set_parent(&widgets_c.albums.grid);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
        add_menu_item(&menu, &popover, "Open Album", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let album = album.clone();
            move || open_album(&widgets_c, &state_c, &album)
        });
        add_menu_item(&menu, &popover, "Play Album", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let album = album.clone();
            move || {
                if let Ok(tracks) = db_call(&state_c, |conn| {
                    tracks::album_tracks(conn, &album.name, &album.artist)
                }) {
                    play_tracks_now(&widgets_c, &state_c, tracks, None);
                }
            }
        });
        add_menu_item(&menu, &popover, "Add Album to Queue", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let album = album.clone();
            move || {
                if let Ok(tracks) = db_call(&state_c, |conn| {
                    tracks::album_tracks(conn, &album.name, &album.artist)
                }) {
                    enqueue_tracks(&widgets_c, &state_c, tracks);
                }
            }
        });
        add_menu_item(&menu, &popover, "View Artist", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let artist = album.artist.clone();
            move || open_artist_named(&widgets_c, &state_c, &artist)
        });
        popover.set_child(Some(&menu));
        present_popover(&popover);
    });
    widgets.albums.grid.add_controller(gesture);
}

fn attach_artist_menu(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(gdk::BUTTON_SECONDARY);
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    gesture.connect_pressed(move |_, _, x, y| {
        let Some(position) = position_at(widgets_c.artists.list.upcast_ref(), x, y) else {
            return;
        };
        let Some(artist) = widgets_c.artists.artist_at(position) else {
            return;
        };
        let popover = gtk::Popover::new();
        popover.set_parent(&widgets_c.artists.list);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
        add_menu_item(&menu, &popover, "Open Artist", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let artist = artist.clone();
            move || open_artist(&widgets_c, &state_c, &artist)
        });
        add_menu_item(&menu, &popover, "Play Artist", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let name = artist.name.clone();
            move || {
                if let Ok(tracks) = db_call(&state_c, |conn| tracks::artist_tracks(conn, &name)) {
                    play_tracks_now(&widgets_c, &state_c, tracks, None);
                }
            }
        });
        add_menu_item(&menu, &popover, "Add Artist to Queue", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let name = artist.name.clone();
            move || {
                if let Ok(tracks) = db_call(&state_c, |conn| tracks::artist_tracks(conn, &name)) {
                    enqueue_tracks(&widgets_c, &state_c, tracks);
                }
            }
        });
        popover.set_child(Some(&menu));
        present_popover(&popover);
    });
    widgets.artists.list.add_controller(gesture);
}

fn attach_playlist_menu(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let gesture = gtk::GestureClick::new();
    gesture.set_button(gdk::BUTTON_SECONDARY);
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    gesture.connect_pressed(move |_, _, x, y| {
        let Some(position) = position_at(widgets_c.playlists.list.upcast_ref(), x, y) else {
            return;
        };
        let Some(playlist) = widgets_c.playlists.playlist_at(position) else {
            return;
        };
        let popover = gtk::Popover::new();
        popover.set_parent(&widgets_c.playlists.list);
        popover.set_pointing_to(Some(&gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        let menu = gtk::Box::new(gtk::Orientation::Vertical, 0);
        add_menu_item(&menu, &popover, "Open Playlist", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let id = playlist.id;
            move || open_playlist_id(&widgets_c, &state_c, id)
        });
        add_menu_item(&menu, &popover, "Play Playlist", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let id = playlist.id;
            move || {
                if let Ok(tracks) = db_call(&state_c, |conn| playlists::playlist_tracks(conn, id)) {
                    play_tracks_now(&widgets_c, &state_c, tracks, None);
                }
            }
        });
        add_menu_item(&menu, &popover, "Add Playlist to Queue", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let id = playlist.id;
            move || {
                if let Ok(tracks) = db_call(&state_c, |conn| playlists::playlist_tracks(conn, id)) {
                    enqueue_tracks(&widgets_c, &state_c, tracks);
                }
            }
        });
        add_menu_item(&menu, &popover, "Delete Playlist", {
            let widgets_c = widgets_c.clone();
            let state_c = state_c.clone();
            let id = playlist.id;
            let name = playlist.name.clone();
            move || {
                confirm(
                    &widgets_c,
                    "Delete Playlist",
                    &format!("Delete “{name}”? Tracks stay in the library, and music files stay on disk."),
                    "Delete",
                    {
                        let widgets_c = widgets_c.clone();
                        let state_c = state_c.clone();
                        move || {
                            match db_call(&state_c, |conn| playlists::delete_playlist(conn, id)) {
                                Ok(()) => {
                                    refresh_playlists(&widgets_c, &state_c);
                                    widgets_c
                                        .toast
                                        .add_toast(adw::Toast::new("Playlist deleted"));
                                }
                                Err(err) => show_error(&widgets_c, &err.to_string()),
                            }
                        }
                    },
                );
            }
        });
        popover.set_child(Some(&menu));
        present_popover(&popover);
    });
    widgets.playlists.list.add_controller(gesture);
}

fn play_tracks_now(
    widgets: &Widgets,
    state: &Rc<RefCell<AppState>>,
    tracks: Vec<Track>,
    start_id: Option<i64>,
) {
    if tracks.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Select a track first"));
        return;
    }
    // Starting a chosen track is a new playback request, so the saved resume
    // point does not carry over even when the same track is selected again.
    state.borrow_mut().pending_restore = PendingRestore::none();
    if let Err(err) = state.borrow_mut().playback.play_tracks(tracks, start_id) {
        show_error(widgets, &err.to_string());
    }
    reconcile_pending_restore(state);
    refresh_queue(widgets, state);
    refresh_recent(widgets, state);
    sync_playback_ui(widgets, state);
}

fn play_next_tracks(widgets: &Widgets, state: &Rc<RefCell<AppState>>, tracks: Vec<Track>) {
    if tracks.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Select a track first"));
        return;
    }
    state.borrow_mut().playback.play_next_many(tracks);
    refresh_queue(widgets, state);
    widgets.toast.add_toast(adw::Toast::new("Playing next"));
}

fn enqueue_tracks(widgets: &Widgets, state: &Rc<RefCell<AppState>>, tracks: Vec<Track>) {
    if tracks.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Select a track first"));
        return;
    }
    let count = tracks.len();
    state.borrow_mut().playback.enqueue(tracks);
    refresh_queue(widgets, state);
    widgets.toast.add_toast(adw::Toast::new(&format!(
        "Added {} to the queue",
        crate::utils::text::count_label(count as i64, "track", "tracks")
    )));
}

fn toggle_favorites(widgets: &Widgets, state: &Rc<RefCell<AppState>>, tracks: Vec<Track>) {
    if tracks.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Select a track first"));
        return;
    }
    let favorite = !tracks.iter().all(|track| track.favorite);
    set_favorite_tracks(widgets, state, tracks, favorite);
}

fn set_favorite_tracks(
    widgets: &Widgets,
    state: &Rc<RefCell<AppState>>,
    tracks: Vec<Track>,
    favorite: bool,
) {
    let ids: Vec<i64> = tracks.iter().map(|track| track.id).collect();
    match db_call(state, |conn| favorites::set_favorites(conn, &ids, favorite)) {
        Ok(_) => {
            widgets.toast.add_toast(adw::Toast::new(if favorite {
                "Added to favorites"
            } else {
                "Removed from favorites"
            }));
            refresh_all(widgets, state);
        }
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn confirm_remove_tracks(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>, tracks: Vec<Track>) {
    if tracks.is_empty() {
        return;
    }
    let count = tracks.len();
    confirm(
        widgets,
        "Remove from Library",
        &format!(
            "Remove {} from the library? The music files will stay on disk.",
            crate::utils::text::count_label(count as i64, "track", "tracks")
        ),
        "Remove",
        {
            let widgets = widgets.clone();
            let state = state.clone();
            move || {
                let ids: Vec<i64> = tracks.iter().map(|track| track.id).collect();
                match db_call(&state, |conn| {
                    tracks::remove_tracks_from_library(conn, &ids)
                }) {
                    Ok(removed) => {
                        state.borrow_mut().playback.drop_missing_tracks();
                        reconcile_pending_restore(&state);
                        refresh_all(&widgets, &state);
                        sync_playback_ui(&widgets, &state);
                        widgets.toast.add_toast(adw::Toast::new(&format!(
                            "Removed {} from the library. Files were not deleted.",
                            crate::utils::text::count_label(removed as i64, "track", "tracks")
                        )));
                    }
                    Err(err) => show_error(&widgets, &err.to_string()),
                }
            }
        },
    );
}

fn handle_engine_event(widgets: &Widgets, state: &Rc<RefCell<AppState>>, event: EngineEvent) {
    match event {
        EngineEvent::TrackChanged(track) => {
            if let Some(track) = track.as_deref() {
                state
                    .borrow_mut()
                    .playback
                    .on_track_changed_from_engine(track);
            }
            // Keep a pending restore when the engine reports the original track.
            // A genuine identity change drops that position before the new track
            // can display, apply, or save it.
            reconcile_pending_restore(state);
            widgets.bar.set_track(track.as_deref());
            refresh_queue(widgets, state);
            refresh_recent(widgets, state);
        }
        EngineEvent::StateChanged(playback_state) => {
            widgets.bar.set_state(playback_state);
        }
        EngineEvent::Position {
            position_ms,
            duration_ms,
        } => {
            let seeking = state.borrow().seeking;
            if state.borrow().pending_restore.is_pending() {
                let (shown_position, shown_duration) = displayed_progress(&state.borrow());
                widgets
                    .bar
                    .set_progress(shown_position, shown_duration, seeking);
            } else {
                widgets.bar.set_progress(position_ms, duration_ms, seeking);
            }
        }
        EngineEvent::Error(message) => {
            show_error(widgets, &message);
        }
        EngineEvent::EndOfStream => {}
        EngineEvent::VolumeChanged(_) | EngineEvent::GaplessTransition { .. } => {}
    }
    push_mpris(state);
}

fn handle_command(widgets: &Widgets, state: &Rc<RefCell<AppState>>, cmd: PlayerCommand) {
    match cmd {
        PlayerCommand::Play => {
            let _ = state.borrow_mut().playback.play();
            apply_restored_position(state);
        }
        PlayerCommand::Pause => {
            let _ = state.borrow_mut().playback.pause();
            apply_restored_position(state);
        }
        PlayerCommand::PlayPause => {
            let _ = state.borrow_mut().playback.play_pause();
            apply_restored_position(state);
        }
        PlayerCommand::Stop => {
            let _ = state.borrow_mut().playback.stop();
        }
        PlayerCommand::Next => {
            let _ = state.borrow_mut().playback.next_track();
            reconcile_pending_restore(state);
        }
        PlayerCommand::Previous => {
            handle_previous(state);
        }
        PlayerCommand::SeekMs(ms) => {
            request_seek(state, ms);
        }
        PlayerCommand::SeekRelativeUs(offset) => {
            let current = displayed_progress(&state.borrow()).0 as i64;
            let next = (current + offset / 1000).max(0) as u64;
            request_seek(state, next);
        }
        PlayerCommand::SetVolume(volume) => {
            state.borrow_mut().playback.set_volume(volume);
            widgets.bar.volume.set_value(volume);
        }
        PlayerCommand::PlayTrack(id) => {
            if let Ok(Some(track)) = db_call(state, |conn| tracks::get_track(conn, id)) {
                let tracks = state.borrow().library_tracks.clone();
                play_tracks_now(widgets, state, tracks, Some(track.id));
            }
        }
        PlayerCommand::Raise => widgets.window.present(),
        PlayerCommand::Quit => widgets.window.close(),
    }
    sync_playback_ui(widgets, state);
}

fn pick_folder(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let dialog = gtk::FileDialog::builder()
        .title("Add Music Folder")
        .modal(true)
        .build();
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    dialog.select_folder(
        Some(&widgets.window),
        gio::Cancellable::NONE,
        move |result| match result {
            Ok(file) => {
                if let Some(path) = file.path() {
                    start_scan(&widgets_c, &state_c, path);
                }
            }
            Err(err) => {
                if !err.matches(gtk::DialogError::Dismissed) {
                    show_error(&widgets_c, &err.to_string());
                }
            }
        },
    );
}

fn rescan_all(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let folders = db_call(state, tracks::list_folders).unwrap_or_default();
    if folders.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Add a music folder first"));
        return;
    }
    let paths: Vec<PathBuf> = folders
        .into_iter()
        .map(|(_, path, _)| PathBuf::from(path))
        .collect();
    start_scan_many(widgets, state, paths);
}

fn start_scan(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>, path: PathBuf) {
    start_scan_many(widgets, state, vec![path]);
}

fn start_scan_many(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>, folders: Vec<PathBuf>) {
    set_scan_visible(widgets, true);
    let scanner = state.borrow().scanner.clone();
    scanner.reset_cancel();
    let (tx, rx) = async_channel::unbounded::<ScanProgress>();
    let cancel = scanner.cancel_flag();

    std::thread::spawn(move || {
        for folder in folders {
            if cancel.load(Ordering::SeqCst) {
                break;
            }
            let tx_progress = tx.clone();
            if let Err(err) = scanner.scan_folder(&folder, |progress| {
                let _ = tx_progress.send_blocking(progress);
            }) {
                let _ = tx.send_blocking(ScanProgress {
                    folder: folder.to_string_lossy().to_string(),
                    discovered: 0,
                    processed: 0,
                    current: String::new(),
                    finished: true,
                    cancelled: false,
                    error: Some(err.to_string()),
                });
            }
        }
    });

    watch_scan(widgets, state, rx);
}

fn start_scan_then_import(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    folders: Vec<PathBuf>,
    files: Vec<PathBuf>,
) {
    set_scan_visible(widgets, true);
    let scanner = state.borrow().scanner.clone();
    scanner.reset_cancel();
    let (tx, rx) = async_channel::unbounded::<ScanProgress>();
    let cancel = scanner.cancel_flag();
    std::thread::spawn(move || {
        for folder in folders {
            if cancel.load(Ordering::SeqCst) {
                let _ = tx.send_blocking(ScanProgress {
                    folder: folder.to_string_lossy().to_string(),
                    discovered: 0,
                    processed: 0,
                    current: String::new(),
                    finished: true,
                    cancelled: true,
                    error: None,
                });
                return;
            }
            let tx_progress = tx.clone();
            if let Err(err) = scanner.scan_folder(&folder, |progress| {
                let _ = tx_progress.send_blocking(progress);
            }) {
                let _ = tx.send_blocking(ScanProgress {
                    folder: folder.to_string_lossy().to_string(),
                    discovered: 0,
                    processed: 0,
                    current: String::new(),
                    finished: true,
                    cancelled: false,
                    error: Some(err.to_string()),
                });
            }
        }
        let total = files.len() as u64;
        let mut processed = 0u64;
        for file in files {
            if cancel.load(Ordering::SeqCst) {
                let _ = tx.send_blocking(ScanProgress {
                    folder: "Imported files".into(),
                    discovered: total,
                    processed,
                    current: String::new(),
                    finished: true,
                    cancelled: true,
                    error: None,
                });
                return;
            }
            processed += 1;
            let current = file.to_string_lossy().to_string();
            let _ = tx.send_blocking(ScanProgress {
                folder: "Imported files".into(),
                discovered: total,
                processed,
                current: current.clone(),
                finished: false,
                cancelled: false,
                error: None,
            });
            if let Err(err) = scanner.import_file(&file) {
                let _ = tx.send_blocking(ScanProgress {
                    folder: "Imported files".into(),
                    discovered: total,
                    processed,
                    current,
                    finished: false,
                    cancelled: false,
                    error: Some(err.to_string()),
                });
            }
        }
        let _ = tx.send_blocking(ScanProgress {
            folder: "Imported files".into(),
            discovered: total,
            processed,
            current: String::new(),
            finished: true,
            cancelled: false,
            error: None,
        });
    });
    watch_scan(widgets, state, rx);
}

fn import_audio_files(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>, files: Vec<PathBuf>) {
    if files.is_empty() {
        return;
    }
    set_scan_visible(widgets, true);
    let scanner = state.borrow().scanner.clone();
    scanner.reset_cancel();
    let (tx, rx) = async_channel::unbounded::<ScanProgress>();
    let total = files.len() as u64;
    std::thread::spawn(move || {
        let mut processed = 0u64;
        for file in files {
            if scanner.cancel_flag().load(Ordering::SeqCst) {
                let _ = tx.send_blocking(ScanProgress {
                    folder: String::new(),
                    discovered: total,
                    processed,
                    current: String::new(),
                    finished: true,
                    cancelled: true,
                    error: None,
                });
                return;
            }
            processed += 1;
            let current = file.to_string_lossy().to_string();
            let _ = tx.send_blocking(ScanProgress {
                folder: "Imported files".into(),
                discovered: total,
                processed,
                current: current.clone(),
                finished: false,
                cancelled: false,
                error: None,
            });
            if let Err(err) = scanner.import_file(&file) {
                let _ = tx.send_blocking(ScanProgress {
                    folder: "Imported files".into(),
                    discovered: total,
                    processed,
                    current,
                    finished: false,
                    cancelled: false,
                    error: Some(err.to_string()),
                });
            }
        }
        let _ = tx.send_blocking(ScanProgress {
            folder: "Imported files".into(),
            discovered: total,
            processed,
            current: String::new(),
            finished: true,
            cancelled: false,
            error: None,
        });
    });
    watch_scan(widgets, state, rx);
}

fn watch_scan(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    rx: async_channel::Receiver<ScanProgress>,
) {
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    glib::spawn_future_local(async move {
        let mut cancelled = false;
        while let Ok(progress) = rx.recv().await {
            if let Some(error) = progress.error {
                show_error(&widgets_c, &error);
            }
            if progress.discovered > 0 {
                widgets_c
                    .scan_progress
                    .set_fraction(progress.processed as f64 / progress.discovered as f64);
            }
            cancelled = progress.cancelled;
            widgets_c.scan_label.set_text(&if progress.cancelled {
                "Scan cancelled".into()
            } else if progress.finished {
                format!("Scanned {} files", progress.processed)
            } else {
                format!(
                    "Scanning {}/{} — {}",
                    progress.processed, progress.discovered, progress.current
                )
            });
            if progress.finished {
                refresh_all(&widgets_c, &state_c);
                state_c.borrow_mut().playback.drop_missing_tracks();
                reconcile_pending_restore(&state_c);
                sync_playback_ui(&widgets_c, &state_c);
            }
        }
        set_scan_visible(&widgets_c, false);
        if !cancelled {
            notify_scan_finished(&widgets_c);
        }
    });
}

fn handle_dropped_paths(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>, paths: Vec<PathBuf>) {
    let classified = classify_drop_paths(&paths);
    let mut folders = Vec::new();
    let mut files = Vec::new();
    let mut rejected = 0usize;
    for item in classified {
        match item.kind {
            DropKind::Folder => folders.push(item.path),
            DropKind::AudioFile => files.push(item.path),
            DropKind::Unsupported | DropKind::Missing => {
                rejected += 1;
                if let Some(reason) = item.reason {
                    tracing::info!("rejected drop: {reason}");
                }
            }
        }
    }
    if rejected > 0 {
        widgets.toast.add_toast(adw::Toast::new(&format!(
            "Ignored {rejected} unsupported or unreadable item(s)"
        )));
    }
    let nothing = folders.is_empty() && files.is_empty();
    if !folders.is_empty() && !files.is_empty() {
        start_scan_then_import(widgets, state, folders, files);
    } else if !folders.is_empty() {
        start_scan_many(widgets, state, folders);
    } else if !files.is_empty() {
        import_audio_files(widgets, state, files);
    }
    if nothing && rejected == 0 {
        widgets
            .toast
            .add_toast(adw::Toast::new("Nothing to import"));
    }
}

fn notify_scan_finished(widgets: &Widgets) {
    widgets
        .toast
        .add_toast(adw::Toast::new("Library scan finished"));
    if let Some(app) = widgets.window.application() {
        let notification = gio::Notification::new("Hedaya");
        notification.set_body(Some("Library scan finished"));
        app.send_notification(Some("hedaya-scan"), &notification);
    }
}

fn set_scan_visible(widgets: &Widgets, visible: bool) {
    if let Some(scan_box) = widgets.scan_progress.parent() {
        scan_box.set_visible(visible);
    }
}

fn refresh_all(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    refresh_library(widgets, state);
    refresh_favorites(widgets, state);
    refresh_recent(widgets, state);
    refresh_added(widgets, state);
    refresh_albums(widgets, state);
    refresh_artists(widgets, state);
    refresh_playlists(widgets, state);
    refresh_queue(widgets, state);
    refresh_folders(widgets, state);
    if !widgets.global_search.text().trim().is_empty() {
        run_global_search(widgets, state);
    }
}

fn refresh_section(widgets: &Widgets, state: &Rc<RefCell<AppState>>, id: &str) {
    match id {
        "favorites" => refresh_favorites(widgets, state),
        "recent" => refresh_recent(widgets, state),
        "added" => refresh_added(widgets, state),
        "folders" => refresh_folders(widgets, state),
        "albums" => refresh_albums(widgets, state),
        "artists" => refresh_artists(widgets, state),
        "playlists" => refresh_playlists(widgets, state),
        "queue" => refresh_queue(widgets, state),
        "library" => refresh_library(widgets, state),
        _ => {}
    }
}

fn db_call<T>(
    state: &Rc<RefCell<AppState>>,
    f: impl FnOnce(&rusqlite::Connection) -> anyhow::Result<T>,
) -> anyhow::Result<T> {
    let db = state.borrow().db.clone();
    db.with_conn(f)
}

fn refresh_library(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let query = widgets.library.search.text().to_string();
    let sort = match widgets.library.sort.selected() {
        1 => TrackSort::Artist,
        2 => TrackSort::Album,
        3 => TrackSort::DateAdded,
        _ => TrackSort::Title,
    };
    let has_folders = db_call(state, tracks::list_folders)
        .map(|folders| !folders.is_empty())
        .unwrap_or(false);
    match db_call(state, |conn| tracks::list_tracks(conn, query.trim(), sort)) {
        Ok(list) => {
            widgets.library.set_tracks(&list, &query, has_folders);
            if query.trim().is_empty() {
                state.borrow_mut().library_tracks = list;
            }
        }
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn refresh_favorites(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    match db_call(state, favorites::list_favorites) {
        Ok(list) => widgets.favorites.set_tracks(&list, "No favorites"),
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn stored_limit(state: &Rc<RefCell<AppState>>, key: &str, fallback: i64) -> i64 {
    db_call(state, |conn| tracks::get_state(conn, key))
        .ok()
        .flatten()
        .and_then(|value| value.parse().ok())
        .unwrap_or(fallback)
}

fn refresh_recent(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let limit = stored_limit(state, "recently_played_limit", 100);
    widgets.recent.set_limit_value(limit);
    match db_call(state, |conn| history::recently_played(conn, limit)) {
        Ok(entries) => {
            let tracks: Vec<Track> = entries.into_iter().map(|entry| entry.track).collect();
            widgets
                .recent
                .set_tracks(&tracks, "No recently played tracks");
            if !tracks.is_empty() {
                widgets
                    .recent
                    .status
                    .set_text(&crate::utils::text::count_label(
                        tracks.len() as i64,
                        "recently played track",
                        "recently played tracks",
                    ));
            }
        }
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn refresh_added(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let limit = stored_limit(state, "recently_added_limit", 100);
    widgets.added.set_limit_value(limit);
    match db_call(state, |conn| tracks::recently_added(conn, limit)) {
        Ok(list) => widgets.added.set_tracks(&list, "Nothing recently added"),
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn refresh_albums(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let query = widgets.albums.search.text().to_string();
    match db_call(state, |conn| tracks::list_albums(conn, query.trim())) {
        Ok(albums) => widgets.albums.set_albums(&albums),
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn refresh_artists(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let query = widgets.artists.search.text().to_string();
    match db_call(state, |conn| tracks::list_artists(conn, query.trim())) {
        Ok(artists) => widgets.artists.set_artists(&artists),
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn refresh_playlists(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    match db_call(state, playlists::list_playlists) {
        Ok(list) => widgets.playlists.set_playlists(&list),
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn refresh_queue(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let tracks = state.borrow().playback.queue.playback_tracks();
    widgets.queue.set_tracks(&tracks);
}

fn refresh_folders(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let folders = db_call(state, tracks::list_folders).unwrap_or_default();
    let exclusions = db_call(state, tracks::exclusion_count).unwrap_or(0);
    let items: Vec<FolderItem> = folders
        .into_iter()
        .map(|(id, path, last_scanned)| FolderItem {
            id,
            path,
            last_scanned,
        })
        .collect();
    widgets.folders.set_folders(&items, exclusions);
}

fn run_global_search(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let query = widgets.global_search.text().to_string();
    if query.trim().is_empty() {
        clear_global_search(widgets, state);
        return;
    }
    if widgets.stack.visible_child_name().as_deref() != Some("search") {
        state.borrow_mut().search_section = widgets.sidebar.selected_id();
    }
    let db = state.borrow().db.clone();
    match search_all(&db, &query) {
        Ok(results) => {
            widgets.search.set_results(query.trim(), &results);
            widgets.stack.set_visible_child_name("search");
        }
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn clear_global_search(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    if !widgets.global_search.text().is_empty() {
        widgets.global_search.set_text("");
    }
    let section = state.borrow().search_section.clone();
    widgets.stack.set_visible_child_name(&section);
    widgets.sidebar.select(&section);
}

fn open_selected_album(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    if let Some(album) = widgets.albums.selected_album() {
        open_album(widgets, state, &album);
    }
}

fn open_album(widgets: &Widgets, state: &Rc<RefCell<AppState>>, album: &Album) {
    match db_call(state, |conn| {
        tracks::album_tracks(conn, &album.name, &album.artist)
    }) {
        Ok(tracks) => {
            widgets.sidebar.select("albums");
            widgets.stack.set_visible_child_name("albums");
            widgets.albums.show_album(album, &tracks);
        }
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn open_selected_artist(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    if let Some(artist) = widgets.artists.selected_artist() {
        open_artist(widgets, state, &artist);
    }
}

fn open_artist(widgets: &Widgets, state: &Rc<RefCell<AppState>>, artist: &Artist) {
    match db_call(state, |conn| tracks::artist_tracks(conn, &artist.name)) {
        Ok(tracks) => {
            widgets.sidebar.select("artists");
            widgets.stack.set_visible_child_name("artists");
            widgets.artists.show_artist(artist, &tracks);
        }
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn open_artist_named(widgets: &Widgets, state: &Rc<RefCell<AppState>>, name: &str) {
    match db_call(state, |conn| tracks::list_artists(conn, "")) {
        Ok(artists) => {
            if let Some(artist) = artists.into_iter().find(|artist| artist.name == name) {
                open_artist(widgets, state, &artist);
            }
        }
        Err(err) => show_error(widgets, &err.to_string()),
    }
}

fn open_album_for_track(widgets: &Widgets, state: &Rc<RefCell<AppState>>, track: &Track) {
    let artist = if track.album_artist.trim().is_empty() {
        track.display_artist().to_string()
    } else {
        track.album_artist.clone()
    };
    let album = Album {
        name: track.display_album().to_string(),
        artist,
        artwork_path: track.artwork_path.clone(),
        track_count: 0,
        year: None,
    };
    open_album(widgets, state, &album);
}

fn open_artist_for_track(widgets: &Widgets, state: &Rc<RefCell<AppState>>, track: &Track) {
    let name = if track.album_artist.trim().is_empty() {
        track.display_artist().to_string()
    } else {
        track.album_artist.clone()
    };
    open_artist_named(widgets, state, &name);
}

fn open_selected_playlist(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    if let Some(playlist) = widgets.playlists.selected_playlist() {
        open_playlist_id(widgets, state, playlist.id);
    }
}

fn open_playlist_id(widgets: &Widgets, state: &Rc<RefCell<AppState>>, id: i64) {
    let playlist = db_call(state, |conn| playlists::get_playlist(conn, id));
    let tracks = db_call(state, |conn| playlists::playlist_tracks(conn, id));
    match (playlist, tracks) {
        (Ok(Some(playlist)), Ok(tracks)) => {
            state.borrow_mut().current_playlist = Some(id);
            widgets.sidebar.select("playlists");
            widgets.stack.set_visible_child_name("playlists");
            widgets.playlists.show_playlist(&playlist, &tracks);
        }
        (Err(err), _) | (_, Err(err)) => show_error(widgets, &err.to_string()),
        _ => {}
    }
}

fn open_search_match(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let Some((album, artist, playlist)) = widgets.search.selected_match() else {
        return;
    };
    widgets.global_search.set_text("");
    if let Some(album) = album {
        open_album(widgets, state, &album);
    } else if let Some(artist) = artist {
        open_artist(widgets, state, &artist);
    } else if let Some(playlist) = playlist {
        open_playlist_id(widgets, state, playlist.id);
    }
}

fn move_playlist_track(widgets: &Widgets, state: &Rc<RefCell<AppState>>, delta: i64) {
    if let (Some(pid), Some(track)) = (
        state.borrow().current_playlist,
        widgets.playlists.selected_detail_track(),
    ) {
        let _ = state
            .borrow()
            .db
            .with_conn(|conn| playlists::move_track(conn, pid, track.id, delta));
        open_playlist_id(widgets, state, pid);
    }
}

fn remove_selected_playlist_tracks(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let Some(pid) = state.borrow().current_playlist else {
        return;
    };
    let selected = widgets.playlists.selected_detail_tracks();
    for track in selected {
        let _ = db_call(state, |conn| playlists::remove_track(conn, pid, track.id));
    }
    open_playlist_id(widgets, state, pid);
    refresh_playlists(widgets, state);
}

fn album_detail_tracks(widgets: &Widgets) -> Vec<Track> {
    tracks_from_store(&widgets.albums.detail_store)
}

fn artist_detail_tracks(widgets: &Widgets) -> Vec<Track> {
    tracks_from_store(&widgets.artists.detail_store)
}

fn playlist_detail_tracks(widgets: &Widgets) -> Vec<Track> {
    tracks_from_store(&widgets.playlists.detail_store)
}

fn current_track_id(state: &AppState) -> Option<i64> {
    state.playback.current_track().map(|track| track.id)
}

fn reconcile_pending_restore(state: &Rc<RefCell<AppState>>) {
    let mut st = state.borrow_mut();
    let current = current_track_id(&st);
    st.pending_restore = st.pending_restore.reconcile(current);
}

fn sync_playback_ui(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    reconcile_pending_restore(state);
    let st = state.borrow();
    widgets.bar.set_track(st.playback.current_track().as_ref());
    widgets.bar.set_state(st.playback.state());
    let (position_ms, duration_ms) = displayed_progress(&st);
    widgets
        .bar
        .set_progress(position_ms, duration_ms, st.seeking);
    widgets
        .bar
        .shuffle
        .set_active(st.playback.queue.shuffle_enabled());
    widgets.bar.set_repeat(st.playback.queue.repeat());
    drop(st);
    push_mpris(state);
}

fn push_mpris(state: &Rc<RefCell<AppState>>) {
    let st = state.borrow();
    if let Some(mpris) = &st.mpris {
        mpris.update(MprisSnapshot {
            state: st.playback.state(),
            track: st.playback.current_track(),
            position_ms: displayed_progress(&st).0,
            duration_ms: displayed_progress(&st).1,
            volume: st.playback.volume(),
            can_next: st.playback.queue.peek_next().is_some()
                || st.playback.queue.repeat() != RepeatMode::Off,
            can_prev: !st.playback.queue.is_empty(),
            can_seek: mpris_can_seek(st.playback.state(), st.playback.current_track().is_some()),
            shuffle: st.playback.queue.shuffle_enabled(),
            repeat: st.playback.queue.repeat().as_str().to_string(),
        });
    }
}

fn restore_settings(state: &Rc<RefCell<AppState>>) {
    let db = state.borrow().db.clone();
    let _ = db.with_conn(|conn| {
        if let Some(volume) = tracks::get_state(conn, "volume")? {
            if let Ok(value) = volume.parse::<f64>() {
                state.borrow_mut().playback.set_volume(value);
            }
        }
        if let Some(shuffle) = tracks::get_state(conn, "shuffle")? {
            state
                .borrow_mut()
                .playback
                .set_shuffle(shuffle == "1" || shuffle == "true");
        }
        if let Some(repeat) = tracks::get_state(conn, "repeat")? {
            state
                .borrow_mut()
                .playback
                .set_repeat(RepeatMode::from_str_lossy(&repeat));
        }
        if let Some(queue) = tracks::get_state(conn, "queue")? {
            if let Ok(restored) = crate::audio::Queue::restore_json(&queue) {
                let mut st = state.borrow_mut();
                st.playback.queue = restored;
                st.playback.arm_gapless_now();
            }
        }
        let last_track_id =
            tracks::get_state(conn, "last_track_id")?.and_then(|value| value.parse::<i64>().ok());
        if let Some(id) = last_track_id {
            let mut st = state.borrow_mut();
            let _ = st.playback.queue.jump_to_track_id(id);
            st.playback.arm_gapless_now();
        }
        let last_position_ms = tracks::get_state(conn, "last_position_ms")?
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(0);
        let current = state
            .borrow()
            .playback
            .current_track()
            .map(|track| track.id);
        state.borrow_mut().pending_restore =
            pending_from_saved(last_track_id, last_position_ms, current);
        Ok(())
    });
}

fn restore_window(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let db = state.borrow().db.clone();
    // Read persisted window state before touching the sidebar. Selecting a row
    // refreshes that section and needs the database lock, which is not reentrant.
    let restored = db.with_conn(|conn| {
        Ok((
            tracks::get_state(conn, "window_width")?,
            tracks::get_state(conn, "window_height")?,
            tracks::get_state(conn, "last_section")?,
        ))
    });
    if let Ok((width, height, section)) = restored {
        if let (Some(w), Some(h)) = (width, height) {
            if let (Ok(width), Ok(height)) = (w.parse::<i32>(), h.parse::<i32>()) {
                widgets
                    .window
                    .set_default_size(width.max(640), height.max(480));
            }
        }
        if let Some(section) = section {
            if section != "search" {
                widgets.sidebar.select(&section);
                widgets.stack.set_visible_child_name(&section);
                state.borrow_mut().search_section = section;
            }
        }
    }
    let (volume, shuffle, repeat, track) = {
        let st = state.borrow();
        (
            st.playback.volume(),
            st.playback.queue.shuffle_enabled(),
            st.playback.queue.repeat(),
            st.playback.current_track(),
        )
    };
    widgets.bar.volume.set_value(volume);
    widgets.bar.shuffle.set_active(shuffle);
    widgets.bar.set_repeat(repeat);
    widgets.bar.set_track(track.as_ref());
    widgets.bar.set_state(PlaybackState::Stopped);
    let (position_ms, duration_ms) = displayed_progress(&state.borrow());
    if position_ms > 0 {
        widgets.bar.set_progress(position_ms, duration_ms, false);
    }
}

fn maybe_first_run(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let folders = db_call(state, tracks::list_folders).unwrap_or_default();
    if folders.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Add a music folder to start your library"));
    }
}

fn displayed_progress(state: &AppState) -> (u64, u64) {
    let engine_duration = state.playback.duration_ms();
    let track_duration = state
        .playback
        .current_track()
        .map(|track| track.duration_ms)
        .unwrap_or(0);
    let duration_ms = if engine_duration > 0 {
        engine_duration
    } else {
        track_duration
    };
    (
        state
            .pending_restore
            .effective_position_ms(state.playback.position_ms(), current_track_id(state)),
        duration_ms,
    )
}

fn request_seek(state: &Rc<RefCell<AppState>>, position_ms: u64) {
    reconcile_pending_restore(state);
    let (engine_active, engine_position_ms, pending, current) = {
        let st = state.borrow();
        (
            engine_can_seek(st.playback.state()),
            st.playback.position_ms(),
            st.pending_restore,
            current_track_id(&st),
        )
    };
    // A stopped or idle engine has no stream to seek. Leave the pending
    // restored position unchanged instead of discarding it.
    let seek_succeeded = engine_active && state.borrow_mut().playback.seek_ms(position_ms).is_ok();
    let decision = decide_seek(
        pending,
        current,
        engine_position_ms,
        position_ms,
        engine_active,
        seek_succeeded,
    );
    state.borrow_mut().pending_restore = decision.pending;
    if decision.notify_seeked {
        if let Some(mpris) = state.borrow().mpris.as_ref() {
            mpris.notify_seeked(position_ms);
        }
    }
}

fn handle_previous(state: &Rc<RefCell<AppState>>) {
    reconcile_pending_restore(state);
    let (effective_position_ms, engine_active, pending, current) = {
        let st = state.borrow();
        (
            displayed_progress(&st).0,
            engine_can_seek(st.playback.state()),
            st.pending_restore,
            current_track_id(&st),
        )
    };
    match previous_action(effective_position_ms) {
        PreviousAction::RestartCurrent => {
            let restart_seek_succeeded =
                engine_active && state.borrow_mut().playback.seek_ms(0).is_ok();
            let restored = restored_after_previous(
                PreviousAction::RestartCurrent,
                pending,
                current,
                engine_active,
                restart_seek_succeeded,
            );
            state.borrow_mut().pending_restore = restored;
        }
        PreviousAction::PreviousTrack => {
            state.borrow_mut().pending_restore = restored_after_previous(
                PreviousAction::PreviousTrack,
                pending,
                current,
                engine_active,
                false,
            );
            let _ = state
                .borrow_mut()
                .playback
                .previous_at(effective_position_ms);
            reconcile_pending_restore(state);
        }
    }
}

fn apply_restored_position(state: &Rc<RefCell<AppState>>) {
    reconcile_pending_restore(state);
    let (position, current) = {
        let st = state.borrow();
        (
            st.pending_restore.seek_target_ms(current_track_id(&st)),
            current_track_id(&st),
        )
    };
    let Some(position) = position else {
        return;
    };
    if current.is_none() {
        return;
    }
    if matches!(
        state.borrow().playback.state(),
        PlaybackState::Playing | PlaybackState::Loading | PlaybackState::Paused
    ) && state.borrow_mut().playback.seek_ms(position).is_ok()
    {
        state.borrow_mut().pending_restore = PendingRestore::none();
    }
}

fn persist_state(
    window: &adw::ApplicationWindow,
    widgets: &Widgets,
    state: &Rc<RefCell<AppState>>,
) {
    reconcile_pending_restore(state);
    let st = state.borrow();
    let _ = st.db.with_conn(|conn| {
        tracks::set_state(conn, "volume", &st.playback.volume().to_string())?;
        tracks::set_state(
            conn,
            "shuffle",
            if st.playback.queue.shuffle_enabled() {
                "1"
            } else {
                "0"
            },
        )?;
        tracks::set_state(conn, "repeat", st.playback.queue.repeat().as_str())?;
        tracks::set_state(conn, "last_section", &widgets.sidebar.selected_id())?;
        let current = current_track_id(&st);
        if let Some(track_id) = current {
            tracks::set_state(conn, "last_track_id", &track_id.to_string())?;
        } else {
            tracks::set_state(conn, "last_track_id", "")?;
        }
        tracks::set_state(
            conn,
            "last_position_ms",
            &persisted_position_ms(st.playback.position_ms(), st.pending_restore, current)
                .to_string(),
        )?;
        if let Ok(json) = st.playback.queue.snapshot_json() {
            tracks::set_state(conn, "queue", &json)?;
        }
        let width = if window.width() > 0 {
            window.width()
        } else {
            window.default_size().0
        };
        let height = if window.height() > 0 {
            window.height()
        } else {
            window.default_size().1
        };
        tracks::set_state(conn, "window_width", &width.to_string())?;
        tracks::set_state(conn, "window_height", &height.to_string())?;
        Ok(())
    });
}

fn prompt_new_playlist(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    prompt_text(&widgets.window, "New Playlist", "Playlist name", "", {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        move |name| {
            if name.trim().is_empty() {
                return;
            }
            let result = state_c
                .borrow()
                .db
                .with_conn(|conn| playlists::create_playlist(conn, name.trim()));
            if let Err(err) = result {
                show_error(&widgets_c, &err.to_string());
            } else {
                widgets_c
                    .toast
                    .add_toast(adw::Toast::new("Playlist created"));
            }
            refresh_playlists(&widgets_c, &state_c);
        }
    });
}

fn rename_current_playlist(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let current = state.borrow().current_playlist;
    if let Some(id) = current {
        let existing = state
            .borrow()
            .db
            .with_conn(|conn| playlists::get_playlist(conn, id))
            .ok()
            .flatten()
            .map(|p| p.name)
            .unwrap_or_default();
        prompt_text(
            &widgets.window,
            "Rename Playlist",
            "Playlist name",
            &existing,
            {
                let widgets_c = widgets.clone();
                let state_c = state.clone();
                move |name| {
                    if name.trim().is_empty() {
                        return;
                    }
                    let _ = state_c
                        .borrow()
                        .db
                        .with_conn(|conn| playlists::rename_playlist(conn, id, name.trim()));
                    open_playlist_id(&widgets_c, &state_c, id);
                    refresh_playlists(&widgets_c, &state_c);
                }
            },
        );
    }
}

fn delete_current_playlist(widgets: &Rc<Widgets>, state: &Rc<RefCell<AppState>>) {
    let Some(id) = state.borrow().current_playlist else {
        return;
    };
    let name = widgets.playlists.detail_title.text().to_string();
    confirm(
        widgets,
        "Delete Playlist",
        &format!("Delete “{name}”? Tracks stay in the library, and music files stay on disk."),
        "Delete",
        {
            let widgets = widgets.clone();
            let state = state.clone();
            move || match db_call(&state, |conn| playlists::delete_playlist(conn, id)) {
                Ok(()) => {
                    state.borrow_mut().current_playlist = None;
                    widgets.playlists.show_browse();
                    refresh_playlists(&widgets, &state);
                    widgets.toast.add_toast(adw::Toast::new("Playlist deleted"));
                }
                Err(err) => show_error(&widgets, &err.to_string()),
            }
        },
    );
}

fn add_tracks_to_playlist_dialog(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    tracks: Vec<Track>,
) {
    if tracks.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Select a track first"));
        return;
    }
    let playlists = db_call(state, playlists::list_playlists).unwrap_or_default();
    if playlists.is_empty() {
        widgets
            .toast
            .add_toast(adw::Toast::new("Create a playlist first"));
        return;
    }
    let dialog = adw::AlertDialog::new(Some("Add to Playlist"), None);
    dialog.add_response("cancel", "Cancel");
    let names: Vec<&str> = playlists.iter().map(|p| p.name.as_str()).collect();
    let dropdown = gtk::DropDown::from_strings(&names);
    dialog.set_extra_child(Some(&dropdown));
    dialog.add_response("add", "Add");
    dialog.set_response_appearance("add", adw::ResponseAppearance::Suggested);
    let widgets_c = widgets.clone();
    let state_c = state.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "add" {
            return;
        }
        let idx = dropdown.selected() as usize;
        if let Some(playlist) = playlists.get(idx) {
            let ids: Vec<i64> = tracks.iter().map(|track| track.id).collect();
            let result = db_call(&state_c, |conn| {
                playlists::add_tracks(conn, playlist.id, &ids)
            });
            match result {
                Ok(added) => {
                    widgets_c.toast.add_toast(adw::Toast::new(&format!(
                        "Added {} to playlist",
                        crate::utils::text::count_label(added as i64, "track", "tracks")
                    )));
                    refresh_playlists(&widgets_c, &state_c);
                }
                Err(err) => show_error(&widgets_c, &err.to_string()),
            }
        }
    });
    dialog.present(Some(&widgets.window));
}

fn prompt_text<F>(
    parent: &adw::ApplicationWindow,
    heading: &str,
    placeholder: &str,
    initial: &str,
    on_accept: F,
) where
    F: Fn(String) + 'static,
{
    let dialog = adw::AlertDialog::new(Some(heading), None);
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("ok", "Save");
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("ok"));
    dialog.set_close_response("cancel");
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.set_text(initial);
    dialog.set_extra_child(Some(&entry));
    dialog.connect_response(None, move |_, response| {
        if response == "ok" {
            on_accept(entry.text().to_string());
        }
    });
    dialog.present(Some(parent));
}

fn confirm<F>(widgets: &Rc<Widgets>, heading: &str, body: &str, action: &str, on_confirm: F)
where
    F: Fn() + 'static,
{
    let dialog = adw::AlertDialog::new(Some(heading), Some(body));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("ok", action);
    dialog.set_response_appearance("ok", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    dialog.connect_response(None, move |_, response| {
        if response == "ok" {
            on_confirm();
        }
    });
    dialog.present(Some(&widgets.window));
}

fn handle_escape(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    if close_open_popover(widgets.window.upcast_ref()) {
        return;
    }
    if !widgets.global_search.text().is_empty()
        || widgets.stack.visible_child_name().as_deref() == Some("search")
    {
        clear_global_search(widgets, state);
        return;
    }
    if widgets.albums.widget.visible_child_name().as_deref() == Some("detail")
        && widgets.stack.visible_child_name().as_deref() == Some("albums")
    {
        widgets.albums.show_browse();
        return;
    }
    if widgets.artists.widget.visible_child_name().as_deref() == Some("detail")
        && widgets.stack.visible_child_name().as_deref() == Some("artists")
    {
        widgets.artists.show_browse();
        return;
    }
    if widgets.playlists.widget.visible_child_name().as_deref() == Some("detail")
        && widgets.stack.visible_child_name().as_deref() == Some("playlists")
    {
        widgets.playlists.show_browse();
        return;
    }
    clear_selection(&widgets.library.list);
    clear_selection(&widgets.favorites.list);
    clear_selection(&widgets.recent.list);
    clear_selection(&widgets.added.list);
    clear_selection(&widgets.queue.list);
}

fn adjust_volume(widgets: &Widgets, state: &Rc<RefCell<AppState>>, delta: f64) {
    let next = (state.borrow().playback.volume() + delta).clamp(0.0, 1.0);
    state.borrow_mut().playback.set_volume(next);
    widgets.bar.volume.set_value(next);
}

fn text_input_focused(window: &adw::ApplicationWindow) -> bool {
    let Some(focus) = gtk::prelude::GtkWindowExt::focus(window) else {
        return false;
    };
    let mut current = Some(focus);
    while let Some(widget) = current {
        if widget.is::<gtk::Text>()
            || widget.is::<gtk::Entry>()
            || widget.is::<gtk::SearchEntry>()
            || widget.is::<gtk::TextView>()
            || widget.is::<gtk::SpinButton>()
        {
            return true;
        }
        current = widget.parent();
    }
    false
}

fn close_open_popover(widget: &gtk::Widget) -> bool {
    if let Some(popover) = widget.downcast_ref::<gtk::Popover>() {
        if popover.is_visible() {
            popover.popdown();
            return true;
        }
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if close_open_popover(&current) {
            return true;
        }
        child = current.next_sibling();
    }
    false
}

fn translated_position(
    source: &gtk::Widget,
    target: &gtk::Widget,
    x: f64,
    y: f64,
) -> Option<(f64, f64)> {
    let point = source.compute_point(target, &gtk::graphene::Point::new(x as f32, y as f32))?;
    Some((f64::from(point.x()), f64::from(point.y())))
}

fn queue_drop_index(
    source: &gtk::Widget,
    list: &gtk::Widget,
    x: f64,
    y: f64,
    len: usize,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let (list_x, list_y) = translated_position(source, list, x, y)?;
    if let Some(position) = position_at(list, list_x, list_y) {
        return Some((position as usize).min(len - 1));
    }
    let width = f64::from(list.width());
    let height = f64::from(list.height());
    if list_x >= 0.0 && list_y >= 0.0 && list_x <= width && list_y <= height {
        Some(len - 1)
    } else {
        None
    }
}

fn position_at(widget: &gtk::Widget, x: f64, y: f64) -> Option<u32> {
    let picked = widget.pick(x, y, gtk::PickFlags::DEFAULT)?;
    let mut current = Some(picked);
    while let Some(widget) = current {
        let name = widget.widget_name();
        if let Some(pos) = name
            .strip_prefix("pos-")
            .and_then(|value| value.parse::<u32>().ok())
        {
            return Some(pos);
        }
        current = widget.parent();
    }
    None
}

fn show_startup_error(app: &adw::Application, err: &anyhow::Error) {
    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Hedaya")
        .default_width(520)
        .default_height(280)
        .build();
    let page = adw::StatusPage::builder()
        .icon_name("dialog-error-symbolic")
        .title("Hedaya could not open the library")
        .description(err.to_string())
        .build();
    window.set_content(Some(&page));
    window.present();
}

fn show_error(widgets: &Widgets, message: &str) {
    tracing::error!("{message}");
    widgets.toast.add_toast(adw::Toast::new(message));
}

fn find_named_button(widget: &gtk::Widget, name: &str) -> Option<gtk::Button> {
    if widget.widget_name() == name {
        return widget.clone().downcast::<gtk::Button>().ok();
    }
    let mut child = widget.first_child();
    while let Some(current) = child {
        if let Some(found) = find_named_button(&current, name) {
            return Some(found);
        }
        child = current.next_sibling();
    }
    None
}
