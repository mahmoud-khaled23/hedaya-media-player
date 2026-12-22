mod common;

use hedaya::database::favorites;
use hedaya::database::history;
use hedaya::database::migrations;
use hedaya::database::playlists;
use hedaya::database::tracks::{self, TrackSort};
use hedaya::database::Database;
use hedaya::library::dnd::{
    classify_drop_paths, decode_drag_payload, encode_queue_index, encode_track_ids, DragPayload,
    DropKind,
};
use hedaya::library::scanner::Scanner;
use hedaya::library::search::search_all;
use hedaya::ui::shortcuts::{resolve_shortcut, ShortcutAction, ShortcutInput};
use rusqlite::Connection;

use common::{env_dirs, sample_track, temp_db, write_wav};

fn insert(db: &Database, title: &str, artist: &str, album: &str, date_added: i64) -> i64 {
    let mut track = sample_track(0, title);
    track.artist = artist.into();
    track.album = album.into();
    track.album_artist = artist.into();
    track.path = format!("/music/{title}.flac");
    track.date_added = date_added;
    db.with_conn(|conn| tracks::upsert_track(conn, &track))
        .unwrap()
}

#[test]
fn favorites_persist_and_cascade() {
    let (_dir, db) = temp_db();
    let id = insert(&db, "Star", "Artist", "Album", 10);
    db.with_conn(|conn| favorites::set_favorite(conn, id, true))
        .unwrap();
    assert!(db.with_conn(|conn| favorites::is_favorite(conn, id)).unwrap());
    let listed = db.with_conn(favorites::list_favorites).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(listed[0].favorite);

    let reopened = Database::open(db.path()).unwrap();
    assert!(reopened
        .with_conn(|conn| favorites::is_favorite(conn, id))
        .unwrap());

    db.with_conn(|conn| favorites::set_favorites(conn, &[id], false))
        .unwrap();
    assert!(!db.with_conn(|conn| favorites::is_favorite(conn, id)).unwrap());

    db.with_conn(|conn| favorites::set_favorite(conn, id, true))
        .unwrap();
    db.with_conn(|conn| tracks::delete_track(conn, id)).unwrap();
    assert_eq!(db.with_conn(favorites::count_favorites).unwrap(), 0);
}

#[test]
fn playback_history_records_plays_and_ignores_duplicates() {
    let (_dir, db) = temp_db();
    let first = insert(&db, "One", "A", "Album", 1);
    let second = insert(&db, "Two", "B", "Album", 2);
    assert!(db.with_conn(|conn| history::record_play(conn, first)).unwrap());
    assert!(!db.with_conn(|conn| history::record_play(conn, first)).unwrap());
    assert!(db.with_conn(|conn| history::record_play(conn, second)).unwrap());
    assert_eq!(db.with_conn(history::history_count).unwrap(), 2);

    let recent = db
        .with_conn(|conn| history::recently_played(conn, 10))
        .unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].track.title, "Two");
    assert!(recent[0].last_played > 0);
    assert_eq!(recent[0].track.artist, "B");
    assert_eq!(recent[0].track.album, "Album");

    db.with_conn(history::clear_history).unwrap();
    assert_eq!(db.with_conn(history::history_count).unwrap(), 0);
    assert!(db
        .with_conn(|conn| history::recently_played(conn, 10))
        .unwrap()
        .is_empty());
}

#[test]
fn recently_added_orders_by_date_and_respects_limit() {
    let (_dir, db) = temp_db();
    insert(&db, "Old", "A", "Album", 10);
    insert(&db, "Mid", "A", "Album", 20);
    insert(&db, "New", "A", "Album", 30);
    let recent = db.with_conn(|conn| tracks::recently_added(conn, 2)).unwrap();
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].title, "New");
    assert_eq!(recent[1].title, "Mid");
}

#[test]
fn search_is_unicode_case_insensitive_across_library_and_playlists() {
    let (_dir, db) = temp_db();
    insert(&db, "Café Noir", "Édith", "Nuit", 1);
    insert(&db, "Morning", "Ann", "Sunrise", 2);
    let playlist = db
        .with_conn(|conn| playlists::create_playlist(conn, "مساء الخير"))
        .unwrap();

    let found = db
        .with_conn(|conn| tracks::list_tracks(conn, "CAFÉ", TrackSort::Title))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Café Noir");

    let artist = db
        .with_conn(|conn| tracks::list_tracks(conn, "édith", TrackSort::Title))
        .unwrap();
    assert_eq!(artist.len(), 1);

    let results = search_all(&db, "مساء").unwrap();
    assert_eq!(results.playlists.len(), 1);
    assert_eq!(results.playlists[0].id, playlist);

    let empty = search_all(&db, "no-such-track").unwrap();
    assert!(empty.is_empty());
}

#[test]
fn migration_from_v1_preserves_existing_library() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hedaya.db");
    {
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE schema_migrations (version INTEGER PRIMARY KEY, applied_at INTEGER NOT NULL);
             CREATE TABLE tracks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                artist TEXT NOT NULL DEFAULT '',
                album TEXT NOT NULL DEFAULT '',
                album_artist TEXT NOT NULL DEFAULT '',
                track_number INTEGER,
                disc_number INTEGER,
                duration_ms INTEGER NOT NULL DEFAULT 0,
                format TEXT NOT NULL DEFAULT '',
                artwork_path TEXT,
                file_size INTEGER NOT NULL DEFAULT 0,
                modified_at INTEGER NOT NULL DEFAULT 0,
                date_added INTEGER NOT NULL
             );
             CREATE TABLE playlists (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
             );
             CREATE TABLE playlist_tracks (
                playlist_id INTEGER NOT NULL,
                track_id INTEGER NOT NULL,
                position INTEGER NOT NULL,
                PRIMARY KEY (playlist_id, track_id)
             );
             CREATE TABLE music_folders (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                path TEXT NOT NULL UNIQUE,
                last_scanned INTEGER
             );
             CREATE TABLE app_state (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO schema_migrations (version, applied_at) VALUES (1, 1);
             INSERT INTO tracks (path, title, artist, album, album_artist, duration_ms, format, file_size, modified_at, date_added)
             VALUES ('/music/keep.flac', 'Keep Me', 'Artist', 'Album', 'Artist', 1000, 'FLAC', 10, 1, 5);
             INSERT INTO playlists (name, created_at, updated_at) VALUES ('Road', 1, 1);
             INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (1, 1, 0);
             INSERT INTO music_folders (path, last_scanned) VALUES ('/music', 1);
             INSERT INTO app_state (key, value) VALUES ('volume', '0.5');",
        )
        .unwrap();
    }

    let db = Database::open(&path).unwrap();
    db.with_conn(|conn| {
        assert_eq!(migrations::schema_version(conn)?, 2);
        let track = tracks::get_track(conn, 1)?.unwrap();
        assert_eq!(track.title, "Keep Me");
        assert!(!track.favorite);
        let playlist = playlists::playlist_tracks(conn, 1)?;
        assert_eq!(playlist.len(), 1);
        assert_eq!(tracks::list_folders(conn)?.len(), 1);
        assert_eq!(tracks::get_state(conn, "volume")?.as_deref(), Some("0.5"));
        let found = tracks::list_tracks(conn, "keep", TrackSort::Title)?;
        assert_eq!(found.len(), 1);
        Ok(())
    })
    .unwrap();
}

#[test]
fn removing_tracks_and_folders_leaves_files_alone() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    std::fs::create_dir_all(&music).unwrap();
    let file = music.join("stay.wav");
    write_wav(&file, 440.0, 0.2);
    let (_db_dir, db) = temp_db();
    Scanner::new(db.clone()).scan_folder(&music, |_| {}).unwrap();
    let track = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap()
        .remove(0);

    db.with_conn(|conn| tracks::remove_tracks_from_library(conn, &[track.id]))
        .unwrap();
    assert!(file.exists());
    assert_eq!(db.with_conn(tracks::count_tracks).unwrap(), 0);

    Scanner::new(db.clone()).scan_folder(&music, |_| {}).unwrap();
    assert_eq!(db.with_conn(tracks::count_tracks).unwrap(), 0);
    assert!(file.exists());

    db.with_conn(tracks::restore_exclusions).unwrap();
    Scanner::new(db.clone()).scan_folder(&music, |_| {}).unwrap();
    assert_eq!(db.with_conn(tracks::count_tracks).unwrap(), 1);

    let folder = music.canonicalize().unwrap();
    db.with_conn(|conn| {
        tracks::remove_folder_from_library(conn, &folder.to_string_lossy())
    })
    .unwrap();
    assert!(music.exists());
    assert!(file.exists());
    assert_eq!(db.with_conn(tracks::count_tracks).unwrap(), 0);
    assert!(db.with_conn(tracks::list_folders).unwrap().is_empty());
}

#[test]
fn batch_playlist_and_favorite_operations() {
    let (_dir, db) = temp_db();
    let a = insert(&db, "A", "Artist", "Album", 1);
    let b = insert(&db, "B", "Artist", "Album", 2);
    let playlist = db
        .with_conn(|conn| playlists::create_playlist(conn, "Batch"))
        .unwrap();
    let added = db
        .with_conn(|conn| playlists::add_tracks(conn, playlist, &[a, b, a]))
        .unwrap();
    assert_eq!(added, 2);
    db.with_conn(|conn| favorites::set_favorites(conn, &[a, b], true))
        .unwrap();
    assert_eq!(db.with_conn(favorites::count_favorites).unwrap(), 2);
}

#[test]
fn drop_classification_and_payloads() {
    let root = tempfile::tempdir().unwrap();
    let music = root.path().join("album");
    std::fs::create_dir_all(&music).unwrap();
    let audio = music.join("song.flac");
    std::fs::write(&audio, b"fake").unwrap();
    let text = root.path().join("notes.txt");
    std::fs::write(&text, b"nope").unwrap();
    let missing = root.path().join("gone.mp3");

    let classified = classify_drop_paths(&[
        music.clone(),
        audio.clone(),
        text.clone(),
        missing.clone(),
    ]);
    assert_eq!(classified[0].kind, DropKind::Folder);
    assert_eq!(classified[1].kind, DropKind::AudioFile);
    assert_eq!(classified[2].kind, DropKind::Unsupported);
    assert_eq!(classified[3].kind, DropKind::Missing);
    assert!(audio.exists());
    assert!(text.exists());

    let payload = encode_track_ids(&[4, 8, 15]);
    assert_eq!(
        decode_drag_payload(&payload),
        Some(DragPayload::Tracks(vec![4, 8, 15]))
    );
    assert_eq!(
        decode_drag_payload(&encode_queue_index(3)),
        Some(DragPayload::QueueIndex(3))
    );
    assert!(decode_drag_payload("not-hedaya").is_none());
}

#[test]
fn keyboard_shortcuts_respect_text_focus() {
    let typing = ShortcutInput {
        key: "space",
        ctrl: false,
        alt: false,
        shift: false,
        text_focused: true,
    };
    assert_eq!(resolve_shortcut(typing), None);
    assert_eq!(
        resolve_shortcut(ShortcutInput {
            key: "Left",
            text_focused: true,
            ..typing
        }),
        None
    );
    assert_eq!(
        resolve_shortcut(ShortcutInput {
            key: "f",
            ctrl: true,
            text_focused: true,
            ..typing
        }),
        Some(ShortcutAction::FocusSearch)
    );
    assert_eq!(
        resolve_shortcut(ShortcutInput {
            key: "space",
            text_focused: false,
            ..typing
        }),
        Some(ShortcutAction::PlayPause)
    );
    assert_eq!(
        resolve_shortcut(ShortcutInput {
            key: "n",
            ctrl: true,
            text_focused: false,
            ..typing
        }),
        Some(ShortcutAction::NewPlaylist)
    );
    assert_eq!(
        resolve_shortcut(ShortcutInput {
            key: "q",
            ctrl: true,
            text_focused: false,
            ..typing
        }),
        Some(ShortcutAction::Quit)
    );
    assert_eq!(
        resolve_shortcut(ShortcutInput {
            key: "Escape",
            text_focused: true,
            ..typing
        }),
        Some(ShortcutAction::Escape)
    );
    assert_eq!(
        resolve_shortcut(ShortcutInput {
            key: "Up",
            ctrl: true,
            text_focused: false,
            ..typing
        }),
        Some(ShortcutAction::VolumeUp)
    );
}
