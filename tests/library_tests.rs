mod common;

use std::fs;
use std::sync::atomic::AtomicBool;

use hedaya::database::tracks::{self, TrackSort};
use hedaya::library::metadata;
use hedaya::library::scanner::{discover_audio_files, Scanner};

use common::{env_dirs, temp_db, write_wav};

#[test]
fn recursive_scan_indexes_supported_files() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    fs::create_dir_all(music.join("nested")).unwrap();
    write_wav(&music.join("one.wav"), 440.0, 0.3);
    write_wav(&music.join("nested").join("two.wav"), 550.0, 0.3);
    fs::write(music.join("notes.txt"), b"ignore").unwrap();

    let (_db_dir, db) = temp_db();
    let scanner = Scanner::new(db.clone());
    scanner.scan_folder(&music, |_| {}).unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    assert_eq!(tracks.len(), 2);
}

#[test]
fn unicode_filenames_are_indexed() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("موسيقى");
    fs::create_dir_all(&music).unwrap();
    write_wav(&music.join("أغنية جميلة.wav"), 440.0, 0.25);

    let (_db_dir, db) = temp_db();
    Scanner::new(db.clone())
        .scan_folder(&music, |_| {})
        .unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    assert_eq!(tracks.len(), 1);
    assert!(tracks[0].path.contains("أغنية جميلة.wav"));
    assert_eq!(tracks[0].title, "أغنية جميلة");
}

#[test]
fn missing_metadata_falls_back_to_filename() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let path = root.path().join("Fallback Title.wav");
    write_wav(&path, 330.0, 0.2);
    let track = metadata::read_track(&path).unwrap();
    assert_eq!(track.title, "Fallback Title");
}

#[test]
fn rescanning_does_not_duplicate_files() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    fs::create_dir_all(&music).unwrap();
    write_wav(&music.join("dup.wav"), 440.0, 0.2);
    let (_db_dir, db) = temp_db();
    let scanner = Scanner::new(db.clone());
    scanner.scan_folder(&music, |_| {}).unwrap();
    scanner.scan_folder(&music, |_| {}).unwrap();
    assert_eq!(db.with_conn(tracks::count_tracks).unwrap(), 1);
}

#[test]
fn deleted_files_are_removed_from_library() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    fs::create_dir_all(&music).unwrap();
    let file = music.join("gone.wav");
    write_wav(&file, 440.0, 0.2);
    let (_db_dir, db) = temp_db();
    let scanner = Scanner::new(db.clone());
    scanner.scan_folder(&music, |_| {}).unwrap();
    fs::remove_file(&file).unwrap();
    scanner.scan_folder(&music, |_| {}).unwrap();
    assert_eq!(db.with_conn(tracks::count_tracks).unwrap(), 0);
}

#[test]
fn modified_files_are_updated() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    fs::create_dir_all(&music).unwrap();
    let file = music.join("mod.wav");
    write_wav(&file, 440.0, 0.2);
    let (_db_dir, db) = temp_db();
    let scanner = Scanner::new(db.clone());
    scanner.scan_folder(&music, |_| {}).unwrap();
    let before = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap()[0]
        .file_size;
    write_wav(&file, 440.0, 0.6);
    scanner.scan_folder(&music, |_| {}).unwrap();
    let after = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap()[0]
        .file_size;
    assert!(after > before);
}

#[test]
fn unsupported_formats_are_ignored() {
    let root = tempfile::tempdir().unwrap();
    let music = root.path().join("music");
    fs::create_dir_all(&music).unwrap();
    fs::write(music.join("song.xyz"), b"not audio").unwrap();
    write_wav(&music.join("ok.wav"), 440.0, 0.2);
    let files = discover_audio_files(&music, &AtomicBool::new(false));
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("ok.wav"));
}

#[test]
fn empty_folder_scan_succeeds() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("empty");
    fs::create_dir_all(&music).unwrap();
    let (_db_dir, db) = temp_db();
    let progress = Scanner::new(db.clone())
        .scan_folder(&music, |_| {})
        .unwrap();
    assert!(progress.finished);
    assert_eq!(progress.discovered, 0);
}

#[test]
fn moved_files_keep_library_identity() {
    let root = tempfile::tempdir().unwrap();
    env_dirs(root.path());
    let music = root.path().join("music");
    fs::create_dir_all(&music).unwrap();
    let original = music.join("old-name.wav");
    write_wav(&original, 440.0, 0.35);
    let (_db_dir, db) = temp_db();
    let scanner = Scanner::new(db.clone());
    scanner.scan_folder(&music, |_| {}).unwrap();
    let original_id = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap()[0]
        .id;
    let renamed = music.join("new-name.wav");
    fs::rename(&original, &renamed).unwrap();
    scanner.scan_folder(&music, |_| {}).unwrap();
    let tracks = db
        .with_conn(|conn| tracks::list_tracks(conn, "", TrackSort::Title))
        .unwrap();
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].id, original_id);
    assert!(tracks[0].path.ends_with("new-name.wav"));
}
