mod common;

use hedaya::database::playlists;
use hedaya::database::tracks::{self, TrackSort};
use hedaya::database::Database;

use common::{sample_track, temp_db};

#[test]
fn schema_and_migrations_apply() {
    let (_dir, db) = temp_db();
    db.with_conn(|conn| {
        let version: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )?;
        assert_eq!(version, 1);
        let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
        assert_eq!(fk, 1);
        Ok(())
    })
    .unwrap();
}

#[test]
fn insert_and_retrieve_track() {
    let (_dir, db) = temp_db();
    let mut track = sample_track(0, "Hello");
    track.path = "/music/hello.flac".into();
    let id = db
        .with_conn(|conn| tracks::upsert_track(conn, &track))
        .unwrap();
    let loaded = db
        .with_conn(|conn| tracks::get_track(conn, id))
        .unwrap()
        .unwrap();
    assert_eq!(loaded.title, "Hello");
    assert_eq!(loaded.path, "/music/hello.flac");
}

#[test]
fn duplicate_paths_are_upserted() {
    let (_dir, db) = temp_db();
    let mut track = sample_track(0, "One");
    track.path = "/music/same.flac".into();
    let id1 = db
        .with_conn(|conn| tracks::upsert_track(conn, &track))
        .unwrap();
    track.title = "Two".into();
    let id2 = db
        .with_conn(|conn| tracks::upsert_track(conn, &track))
        .unwrap();
    assert_eq!(id1, id2);
    let count = db.with_conn(tracks::count_tracks).unwrap();
    assert_eq!(count, 1);
    let loaded = db
        .with_conn(|conn| tracks::get_track(conn, id1))
        .unwrap()
        .unwrap();
    assert_eq!(loaded.title, "Two");
}

#[test]
fn search_and_sort_tracks() {
    let (_dir, db) = temp_db();
    for (title, artist) in [("Beta", "Zed"), ("Alpha", "Ann")] {
        let mut track = sample_track(0, title);
        track.artist = artist.into();
        track.path = format!("/music/{title}.flac");
        db.with_conn(|conn| tracks::upsert_track(conn, &track))
            .unwrap();
    }
    let found = db
        .with_conn(|conn| tracks::list_tracks(conn, "alp", TrackSort::Title))
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].title, "Alpha");
    let sorted = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    assert_eq!(sorted[0].title, "Alpha");
}

#[test]
fn foreign_keys_cascade_playlist_rows() {
    let (_dir, db) = temp_db();
    let mut track = sample_track(0, "Song");
    track.path = "/music/song.flac".into();
    let track_id = db
        .with_conn(|conn| tracks::upsert_track(conn, &track))
        .unwrap();
    let playlist_id = db
        .with_conn(|conn| playlists::create_playlist(conn, "Mix"))
        .unwrap();
    db.with_conn(|conn| playlists::add_track(conn, playlist_id, track_id))
        .unwrap();
    db.with_conn(|conn| tracks::delete_track(conn, track_id))
        .unwrap();
    let remaining = db
        .with_conn(|conn| playlists::playlist_tracks(conn, playlist_id))
        .unwrap();
    assert!(remaining.is_empty());
}

#[test]
fn in_memory_database_opens() {
    let db = Database::open_in_memory().unwrap();
    assert_eq!(db.with_conn(tracks::count_tracks).unwrap(), 0);
}
