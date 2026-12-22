use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::Ordering;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::audio::events::{EngineEvent, PlayerCommand};
use crate::audio::PlaybackController;
use crate::config::{APP_ID, APP_NAME, POSITION_POLL_MS};
use crate::database::playlists;
use crate::database::tracks::{self, TrackSort};
use crate::database::Database;
use crate::library::scanner::{ScanProgress, Scanner};
use crate::models::{PlaybackState, RepeatMode, Track};
use crate::mpris::{start_mpris, MprisHandle, MprisSnapshot};
use crate::ui::album_view::AlbumView;
use crate::ui::artist_view::ArtistView;
use crate::ui::library_view::LibraryView;
use crate::ui::now_playing::QueueView;
use crate::ui::playback_bar::PlaybackBar;
use crate::ui::playlist_view::PlaylistView;
use crate::ui::sidebar::{wrap_sidebar, Sidebar};

struct AppState {
    db: Database,
    playback: PlaybackController,
    scanner: Scanner,
    mpris: Option<MprisHandle>,
    library_tracks: Vec<Track>,
    current_playlist: Option<i64>,
    seeking: bool,
    restored_position_ms: u64,
}

struct Widgets {
    window: adw::ApplicationWindow,
    toast: adw::ToastOverlay,
    split: adw::OverlaySplitView,
    stack: gtk::Stack,
    sidebar: Sidebar,
    library: LibraryView,
    albums: AlbumView,
    artists: ArtistView,
    playlists: PlaylistView,
    queue: QueueView,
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
        .playback-bar { padding: 6px; }
        ",
    );
    if let Some(display) = gtk::gdk::Display::default() {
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
        restored_position_ms: 0,
    }));

    restore_settings(&state);

    let widgets = Rc::new(build_widgets(app));
    connect_ui(&widgets, &state, cmd_tx);
    refresh_all(&widgets, &state);
    restore_window(&widgets, &state);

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
    glib::timeout_add_local(std::time::Duration::from_millis(POSITION_POLL_MS as u64), move || {
        let active = {
            let mut st = state_poll.borrow_mut();
            let active = matches!(
                st.playback.state(),
                PlaybackState::Playing | PlaybackState::Loading
            );
            if active {
                st.playback.poll();
            }
            active
        };
        if active {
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
        .default_width(1100)
        .default_height(720)
        .build();
    window.set_icon_name(Some(APP_ID));

    let sidebar = Sidebar::new();
    let library = LibraryView::new();
    let albums = AlbumView::new();
    let artists = ArtistView::new();
    let playlists = PlaylistView::new();
    let queue = QueueView::new();
    let bar = PlaybackBar::new();

    let stack = gtk::Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.add_named(&library.widget, Some("library"));
    stack.add_named(&albums.widget, Some("albums"));
    stack.add_named(&artists.widget, Some("artists"));
    stack.add_named(&playlists.widget, Some("playlists"));
    stack.add_named(&queue.widget, Some("queue"));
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

    let header = adw::HeaderBar::new();
    header.pack_start(&toggle_sidebar);
    header.pack_end(&add_folder);
    header.pack_end(&rescan);
    header.set_title_widget(Some(&adw::WindowTitle::new(APP_NAME, "Music")));

    let scan_label = gtk::Label::new(Some(""));
    scan_label.set_xalign(0.0);
    scan_label.add_css_class("dim-label");
    let scan_progress = gtk::ProgressBar::new();
    scan_progress.set_hexpand(true);
    let cancel_scan = gtk::Button::with_label("Cancel");
    let scan_box = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    scan_box.set_margin_start(8);
    scan_box.set_margin_end(8);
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
    split.set_min_sidebar_width(200.0);
    split.set_max_sidebar_width(260.0);

    let toast = adw::ToastOverlay::new();
    toast.set_child(Some(&split));
    window.set_content(Some(&toast));

    window.set_help_overlay(None::<&gtk::ShortcutsWindow>);

    Widgets {
        window,
        toast,
        split,
        stack,
        sidebar,
        library,
        albums,
        artists,
        playlists,
        queue,
        bar,
        scan_label,
        scan_progress,
        cancel_scan,
    }
}

fn connect_ui(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    cmd_tx: async_channel::Sender<PlayerCommand>,
) {
    let widgets_clone = widgets.clone();
    widgets.sidebar.list.connect_row_selected(move |_, row| {
        if let Some(row) = row {
            let id = row.widget_name();
            widgets_clone.stack.set_visible_child_name(&id);
            if id == "albums" {
                widgets_clone.albums.show_browse();
            }
            if id == "artists" {
                widgets_clone.artists.show_browse();
            }
            if id == "playlists" {
                widgets_clone.playlists.show_browse();
            }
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

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.search.connect_search_changed(move |_| {
            refresh_library(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.sort.connect_selected_notify(move |_| {
            refresh_library(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.list.connect_activate(move |_, _| {
            if let Some(track) = widgets_c.library.selected_track() {
                play_from_library(&widgets_c, &state_c, track);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.play_btn.connect_clicked(move |_| {
            if let Some(track) = widgets_c.library.selected_track() {
                play_from_library(&widgets_c, &state_c, track);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.play_next_btn.connect_clicked(move |_| {
            if let Some(track) = widgets_c.library.selected_track() {
                state_c.borrow_mut().playback.play_next(track);
                refresh_queue(&widgets_c, &state_c);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.queue_btn.connect_clicked(move |_| {
            if let Some(track) = widgets_c.library.selected_track() {
                state_c.borrow_mut().playback.enqueue(vec![track]);
                refresh_queue(&widgets_c, &state_c);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.library.playlist_btn.connect_clicked(move |_| {
            if let Some(track) = widgets_c.library.selected_track() {
                add_track_to_playlist_dialog(&widgets_c, &state_c, track);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.albums.search.connect_search_changed(move |_| {
            refresh_albums(&widgets_c, &state_c);
        });
    }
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
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.albums.detail_list.connect_activate(move |_, _| {
            if let Some(track) = widgets_c.albums.selected_detail_track() {
                let tracks = album_detail_tracks(&widgets_c);
                let _ = state_c
                    .borrow_mut()
                    .playback
                    .play_tracks(tracks, Some(track.id));
                sync_playback_ui(&widgets_c, &state_c);
            }
        });
    }
    if let Some(btn) = widgets.albums.play_album_button() {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            let tracks = album_detail_tracks(&widgets_c);
            if let Err(err) = state_c.borrow_mut().playback.play_tracks(tracks, None) {
                show_error(&widgets_c, &err.to_string());
            }
            sync_playback_ui(&widgets_c, &state_c);
        });
    }

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.artists.search.connect_search_changed(move |_| {
            refresh_artists(&widgets_c, &state_c);
        });
    }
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
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.artists.detail_list.connect_activate(move |_, _| {
            if let Some(track) = widgets_c.artists.selected_detail_track() {
                let tracks = artist_detail_tracks(&widgets_c);
                let _ = state_c
                    .borrow_mut()
                    .playback
                    .play_tracks(tracks, Some(track.id));
                sync_playback_ui(&widgets_c, &state_c);
            }
        });
    }
    if let Some(btn) = widgets.artists.play_artist_button() {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            let tracks = artist_detail_tracks(&widgets_c);
            if let Err(err) = state_c.borrow_mut().playback.play_tracks(tracks, None) {
                show_error(&widgets_c, &err.to_string());
            }
            sync_playback_ui(&widgets_c, &state_c);
        });
    }

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.new_button.connect_clicked(move |_| {
            prompt_text(
                &widgets_c.window,
                "New Playlist",
                "Playlist name",
                "",
                {
                    let widgets_c = widgets_c.clone();
                    let state_c = state_c.clone();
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
                        }
                        refresh_playlists(&widgets_c, &state_c);
                    }
                },
            );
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
                    Ok(tracks) => {
                        if let Err(err) = state_c.borrow_mut().playback.play_tracks(tracks, None) {
                            show_error(&widgets_c, &err.to_string());
                        }
                    }
                    Err(err) => show_error(&widgets_c, &err.to_string()),
                }
                sync_playback_ui(&widgets_c, &state_c);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.add_queue_button.connect_clicked(move |_| {
            if let Some(id) = state_c.borrow().current_playlist {
                match db_call(&state_c, |conn| playlists::playlist_tracks(conn, id)) {
                    Ok(tracks) => state_c.borrow_mut().playback.enqueue(tracks),
                    Err(err) => show_error(&widgets_c, &err.to_string()),
                }
                refresh_queue(&widgets_c, &state_c);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.rename_button.connect_clicked(move |_| {
            let current = state_c.borrow().current_playlist;
            if let Some(id) = current {
                let existing = state_c
                    .borrow()
                    .db
                    .with_conn(|conn| playlists::get_playlist(conn, id))
                    .ok()
                    .flatten()
                    .map(|p| p.name)
                    .unwrap_or_default();
                prompt_text(
                    &widgets_c.window,
                    "Rename Playlist",
                    "Playlist name",
                    &existing,
                    {
                        let widgets_c = widgets_c.clone();
                        let state_c = state_c.clone();
                        move |name| {
                            if name.trim().is_empty() {
                                return;
                            }
                            let _ = state_c.borrow().db.with_conn(|conn| {
                                playlists::rename_playlist(conn, id, name.trim())
                            });
                            open_playlist_id(&widgets_c, &state_c, id);
                            refresh_playlists(&widgets_c, &state_c);
                        }
                    },
                );
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.delete_button.connect_clicked(move |_| {
            if let Some(id) = state_c.borrow().current_playlist {
                let _ = state_c
                    .borrow()
                    .db
                    .with_conn(|conn| playlists::delete_playlist(conn, id));
                state_c.borrow_mut().current_playlist = None;
                widgets_c.playlists.show_browse();
                refresh_playlists(&widgets_c, &state_c);
            }
        });
    }
    if let Some(btn) = widgets.playlists.action_button("remove-track") {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        btn.connect_clicked(move |_| {
            if let (Some(pid), Some(track)) = (
                state_c.borrow().current_playlist,
                widgets_c.playlists.selected_detail_track(),
            ) {
                let _ = state_c
                    .borrow()
                    .db
                    .with_conn(|conn| playlists::remove_track(conn, pid, track.id));
                open_playlist_id(&widgets_c, &state_c, pid);
            }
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
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.playlists.detail_list.connect_activate(move |_, _| {
            if let Some(track) = widgets_c.playlists.selected_detail_track() {
                let tracks = playlist_detail_tracks(&widgets_c);
                let _ = state_c
                    .borrow_mut()
                    .playback
                    .play_tracks(tracks, Some(track.id));
                sync_playback_ui(&widgets_c, &state_c);
            }
        });
    }

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.clear.connect_clicked(move |_| {
            state_c.borrow_mut().playback.clear_queue();
            refresh_queue(&widgets_c, &state_c);
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.remove.connect_clicked(move |_| {
            if let Some(index) = widgets_c.queue.selected_index() {
                state_c
                    .borrow_mut()
                    .playback
                    .remove_queue_index(index as usize);
                refresh_queue(&widgets_c, &state_c);
                sync_playback_ui(&widgets_c, &state_c);
            }
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.up.connect_clicked(move |_| {
            if let Some(index) = widgets_c.queue.selected_index() {
                if index > 0 {
                    state_c.borrow_mut().playback.move_queue_item(
                        index as usize,
                        index as usize - 1,
                    );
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
                    state_c.borrow_mut().playback.move_queue_item(
                        index as usize,
                        index as usize + 1,
                    );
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
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.queue.list.connect_activate(move |_, pos| {
            let tracks = state_c.borrow().playback.queue.playback_tracks();
            if let Some(track) = tracks.get(pos as usize).cloned() {
                let _ = state_c
                    .borrow_mut()
                    .playback
                    .play_tracks(tracks, Some(track.id));
                sync_playback_ui(&widgets_c, &state_c);
            }
        });
    }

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
            let _ = state_c.borrow_mut().playback.next();
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.bar.prev.connect_clicked(move |_| {
            let _ = state_c.borrow_mut().playback.previous();
            sync_playback_ui(&widgets_c, &state_c);
        });
    }
    {
        let state_c = state.clone();
        widgets.bar.seek.connect_change_value(move |_, _, value| {
            state_c.borrow_mut().seeking = true;
            let position = value.max(0.0) as u64;
            let _ = state_c.borrow_mut().playback.seek_ms(position);
            if let Some(mpris) = state_c.borrow().mpris.as_ref() {
                mpris.notify_seeked(position);
            }
            state_c.borrow_mut().seeking = false;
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

    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        widgets.window.connect_close_request(move |window| {
            persist_state(window, &widgets_c, &state_c);
            glib::Propagation::Proceed
        });
    }

    let key = gtk::EventControllerKey::new();
    {
        let widgets_c = widgets.clone();
        let state_c = state.clone();
        key.connect_key_pressed(move |_, key, _, _| {
            if key == gtk::gdk::Key::space {
                let _ = state_c.borrow_mut().playback.play_pause();
                sync_playback_ui(&widgets_c, &state_c);
                glib::Propagation::Stop
            } else if key == gtk::gdk::Key::Right {
                let _ = state_c.borrow_mut().playback.next();
                sync_playback_ui(&widgets_c, &state_c);
                glib::Propagation::Stop
            } else if key == gtk::gdk::Key::Left {
                let _ = state_c.borrow_mut().playback.previous();
                sync_playback_ui(&widgets_c, &state_c);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
    }
    widgets.window.add_controller(key);

    let _ = cmd_tx;
}

fn play_from_library(widgets: &Widgets, state: &Rc<RefCell<AppState>>, track: Track) {
    let tracks = state.borrow().library_tracks.clone();
    if let Err(err) = state
        .borrow_mut()
        .playback
        .play_tracks(tracks, Some(track.id))
    {
        show_error(widgets, &err.to_string());
    }
    refresh_queue(widgets, state);
    sync_playback_ui(widgets, state);
}

fn handle_engine_event(widgets: &Widgets, state: &Rc<RefCell<AppState>>, event: EngineEvent) {
    match event {
        EngineEvent::TrackChanged(track) => {
            if let Some(track) = track.as_ref() {
                state.borrow_mut().playback.on_track_changed_from_engine(track);
            }
            widgets.bar.set_track(track.as_ref());
            refresh_queue(widgets, state);
        }
        EngineEvent::StateChanged(playback_state) => {
            widgets.bar.set_state(playback_state);
        }
        EngineEvent::Position {
            position_ms,
            duration_ms,
        } => {
            let seeking = state.borrow().seeking;
            widgets.bar.set_progress(position_ms, duration_ms, seeking);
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
        }
        PlayerCommand::PlayPause => {
            let _ = state.borrow_mut().playback.play_pause();
        }
        PlayerCommand::Stop => {
            let _ = state.borrow_mut().playback.stop();
        }
        PlayerCommand::Next => {
            let _ = state.borrow_mut().playback.next();
        }
        PlayerCommand::Previous => {
            let _ = state.borrow_mut().playback.previous();
        }
        PlayerCommand::SeekMs(ms) => {
            let _ = state.borrow_mut().playback.seek_ms(ms);
            if let Some(mpris) = state.borrow().mpris.as_ref() {
                mpris.notify_seeked(ms);
            }
        }
        PlayerCommand::SeekRelativeUs(offset) => {
            let current = state.borrow().playback.position_ms() as i64;
            let next = (current + offset / 1000).max(0) as u64;
            let _ = state.borrow_mut().playback.seek_ms(next);
            if let Some(mpris) = state.borrow().mpris.as_ref() {
                mpris.notify_seeked(next);
            }
        }
        PlayerCommand::SetVolume(volume) => {
            state.borrow_mut().playback.set_volume(volume);
            widgets.bar.volume.set_value(volume);
        }
        PlayerCommand::PlayTrack(id) => {
            if let Ok(Some(track)) = db_call(state, |conn| tracks::get_track(conn, id))
            {
                play_from_library(widgets, state, track);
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
    let paths: Vec<PathBuf> = folders.into_iter().map(|(_, path, _)| PathBuf::from(path)).collect();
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

    let widgets_c = widgets.clone();
    let state_c = state.clone();
    glib::spawn_future_local(async move {
        while let Ok(progress) = rx.recv().await {
            if let Some(error) = progress.error {
                show_error(&widgets_c, &error);
            }
            if progress.discovered > 0 {
                widgets_c
                    .scan_progress
                    .set_fraction(progress.processed as f64 / progress.discovered as f64);
            }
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
            }
        }
        set_scan_visible(&widgets_c, false);
    });
}

fn set_scan_visible(widgets: &Widgets, visible: bool) {
    if let Some(scan_box) = widgets.scan_progress.parent() {
        scan_box.set_visible(visible);
    }
}

fn refresh_all(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    refresh_library(widgets, state);
    refresh_albums(widgets, state);
    refresh_artists(widgets, state);
    refresh_playlists(widgets, state);
    refresh_queue(widgets, state);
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
    match db_call(state, |conn| tracks::list_tracks(conn, query.trim(), sort)) {
        Ok(list) => {
            widgets.library.set_tracks(&list);
            if query.trim().is_empty() {
                state.borrow_mut().library_tracks = list;
            }
        }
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

fn open_selected_album(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    if let Some(album) = widgets.albums.selected_album() {
        match db_call(state, |conn| {
            tracks::album_tracks(conn, &album.name, &album.artist)
        }) {
            Ok(tracks) => widgets.albums.show_album(&album, &tracks),
            Err(err) => show_error(widgets, &err.to_string()),
        }
    }
}

fn open_selected_artist(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    if let Some(artist) = widgets.artists.selected_artist() {
        match db_call(state, |conn| tracks::artist_tracks(conn, &artist.name)) {
            Ok(tracks) => widgets.artists.show_artist(&artist, &tracks),
            Err(err) => show_error(widgets, &err.to_string()),
        }
    }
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
            widgets.playlists.show_playlist(&playlist, &tracks);
        }
        (Err(err), _) | (_, Err(err)) => show_error(widgets, &err.to_string()),
        _ => {}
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

fn album_detail_tracks(widgets: &Widgets) -> Vec<Track> {
    tracks_from_store(&widgets.albums.detail_store)
}

fn artist_detail_tracks(widgets: &Widgets) -> Vec<Track> {
    tracks_from_store(&widgets.artists.detail_store)
}

fn playlist_detail_tracks(widgets: &Widgets) -> Vec<Track> {
    tracks_from_store(&widgets.playlists.detail_store)
}

fn tracks_from_store(store: &gio::ListStore) -> Vec<Track> {
    let mut tracks = Vec::new();
    for i in 0..store.n_items() {
        if let Some(obj) = store.item(i).and_downcast::<glib::BoxedAnyObject>() {
            tracks.push(obj.borrow::<Track>().clone());
        }
    }
    tracks
}

fn sync_playback_ui(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let st = state.borrow();
    widgets.bar.set_track(st.playback.current_track().as_ref());
    widgets.bar.set_state(st.playback.state());
    widgets.bar.set_progress(
        st.playback.position_ms(),
        st.playback.duration_ms(),
        st.seeking,
    );
    widgets.bar.shuffle.set_active(st.playback.queue.shuffle_enabled());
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
            position_ms: st.playback.position_ms(),
            duration_ms: st.playback.duration_ms(),
            volume: st.playback.volume(),
            can_next: st.playback.queue.peek_next().is_some()
                || st.playback.queue.repeat() != RepeatMode::Off,
            can_prev: !st.playback.queue.is_empty(),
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
        if let Some(track_id) = tracks::get_state(conn, "last_track_id")? {
            if let Ok(id) = track_id.parse::<i64>() {
                let mut st = state.borrow_mut();
                let _ = st.playback.queue.jump_to_track_id(id);
                st.playback.arm_gapless_now();
            }
        }
        if let Some(pos) = tracks::get_state(conn, "last_position_ms")? {
            if let Ok(ms) = pos.parse::<u64>() {
                state.borrow_mut().restored_position_ms = ms;
            }
        }
        Ok(())
    });
}

fn restore_window(widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
    let db = state.borrow().db.clone();
    let _ = db.with_conn(|conn| {
        if let (Some(w), Some(h)) = (
            tracks::get_state(conn, "window_width")?,
            tracks::get_state(conn, "window_height")?,
        ) {
            if let (Ok(width), Ok(height)) = (w.parse::<i32>(), h.parse::<i32>()) {
                widgets.window.set_default_size(width.max(640), height.max(480));
            }
        }
        if let Some(section) = tracks::get_state(conn, "last_section")? {
            widgets.sidebar.select(&section);
            widgets.stack.set_visible_child_name(&section);
        }
        Ok(())
    });
    widgets
        .bar
        .volume
        .set_value(state.borrow().playback.volume());
    widgets
        .bar
        .shuffle
        .set_active(state.borrow().playback.queue.shuffle_enabled());
    widgets
        .bar
        .set_repeat(state.borrow().playback.queue.repeat());
    widgets
        .bar
        .set_track(state.borrow().playback.current_track().as_ref());
    // Restore browsing context only. Never auto-start audio.
    widgets.bar.set_state(PlaybackState::Stopped);
}

fn apply_restored_position(state: &Rc<RefCell<AppState>>) {
    let position = state.borrow().restored_position_ms;
    if position == 0 {
        return;
    }
    if matches!(
        state.borrow().playback.state(),
        PlaybackState::Playing | PlaybackState::Loading | PlaybackState::Paused
    ) {
        let _ = state.borrow_mut().playback.seek_ms(position);
        state.borrow_mut().restored_position_ms = 0;
    }
}

fn persist_state(window: &adw::ApplicationWindow, widgets: &Widgets, state: &Rc<RefCell<AppState>>) {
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
        if let Some(track) = st.playback.current_track() {
            tracks::set_state(conn, "last_track_id", &track.id.to_string())?;
        }
        tracks::set_state(
            conn,
            "last_position_ms",
            &st.playback.position_ms().to_string(),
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

fn add_track_to_playlist_dialog(
    widgets: &Rc<Widgets>,
    state: &Rc<RefCell<AppState>>,
    track: Track,
) {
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
            let result = db_call(&state_c, |conn| {
                playlists::add_track(conn, playlist.id, track.id)
            });
            if let Err(err) = result {
                show_error(&widgets_c, &err.to_string());
            } else {
                widgets_c
                    .toast
                    .add_toast(adw::Toast::new("Added to playlist"));
                refresh_playlists(&widgets_c, &state_c);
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
