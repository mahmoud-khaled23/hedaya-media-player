mod common;

use hedaya::database::playlists;
use hedaya::database::tracks;

use common::{sample_track, temp_db};

fn insert_named(db: &hedaya::database::Database, title: &str) -> i64 {
    let mut track = sample_track(0, title);
    track.path = format!("/music/{title}.flac");
    db.with_conn(|conn| tracks::upsert_track(conn, &track))
        .unwrap()
}

#[test]
fn playlist_crud_and_ordering() {
    let (_dir, db) = temp_db();
    let a = insert_named(&db, "A");
    let b = insert_named(&db, "B");
    let c = insert_named(&db, "C");

    let id = db
        .with_conn(|conn| playlists::create_playlist(conn, "Road"))
        .unwrap();
    db.with_conn(|conn| playlists::add_track(conn, id, a))
        .unwrap();
    db.with_conn(|conn| playlists::add_track(conn, id, b))
        .unwrap();
    db.with_conn(|conn| playlists::add_track(conn, id, c))
        .unwrap();

    let tracks = db
        .with_conn(|conn| playlists::playlist_tracks(conn, id))
        .unwrap();
    assert_eq!(
        tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
        vec!["A", "B", "C"]
    );

    db.with_conn(|conn| playlists::reorder(conn, id, &[c, a, b]))
        .unwrap();
    let tracks = db
        .with_conn(|conn| playlists::playlist_tracks(conn, id))
        .unwrap();
    assert_eq!(
        tracks.iter().map(|t| t.title.as_str()).collect::<Vec<_>>(),
        vec!["C", "A", "B"]
    );

    db.with_conn(|conn| playlists::move_track(conn, id, a, 1))
        .unwrap();
    db.with_conn(|conn| playlists::remove_track(conn, id, c))
        .unwrap();
    db.with_conn(|conn| playlists::rename_playlist(conn, id, "Road Trip"))
        .unwrap();

    let playlist = db
        .with_conn(|conn| playlists::get_playlist(conn, id))
        .unwrap()
        .unwrap();
    assert_eq!(playlist.name, "Road Trip");
    assert_eq!(playlist.track_count, 2);

    db.with_conn(|conn| playlists::delete_playlist(conn, id))
        .unwrap();
    assert!(db
        .with_conn(|conn| playlists::get_playlist(conn, id))
        .unwrap()
        .is_none());
    // Underlying tracks remain.
    assert!(db
        .with_conn(|conn| tracks::get_track(conn, a))
        .unwrap()
        .is_some());
}

#[test]
fn playlist_order_survives_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("hedaya.db");
    let track_id;
    let playlist_id;
    {
        let db = hedaya::database::Database::open(&path).unwrap();
        track_id = insert_named(&db, "Persist");
        playlist_id = db
            .with_conn(|conn| playlists::create_playlist(conn, "Saved"))
            .unwrap();
        db.with_conn(|conn| playlists::add_track(conn, playlist_id, track_id))
            .unwrap();
    }
    let db = hedaya::database::Database::open(&path).unwrap();
    let tracks = db
        .with_conn(|conn| playlists::playlist_tracks(conn, playlist_id))
        .unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].title, "Persist");
}
