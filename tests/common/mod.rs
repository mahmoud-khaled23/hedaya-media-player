#![allow(dead_code)]

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

use hedaya::database::Database;
use hedaya::models::Track;

pub fn write_wav(path: &Path, freq: f32, seconds: f32) {
    let sample_rate = 44_100u32;
    let samples = (sample_rate as f32 * seconds) as u32;
    let mut data = Vec::with_capacity(samples as usize * 2);
    for i in 0..samples {
        let t = i as f32 / sample_rate as f32;
        let value = (t * freq * 2.0 * std::f32::consts::PI).sin();
        let sample = (value * 0.4 * i16::MAX as f32) as i16;
        data.extend_from_slice(&sample.to_le_bytes());
    }
    let mut file = File::create(path).unwrap();
    let data_len = data.len() as u32;
    let riff_len = 36 + data_len;
    file.write_all(b"RIFF").unwrap();
    file.write_all(&riff_len.to_le_bytes()).unwrap();
    file.write_all(b"WAVEfmt ").unwrap();
    file.write_all(&16u32.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&1u16.to_le_bytes()).unwrap();
    file.write_all(&sample_rate.to_le_bytes()).unwrap();
    file.write_all(&(sample_rate * 2).to_le_bytes()).unwrap();
    file.write_all(&2u16.to_le_bytes()).unwrap();
    file.write_all(&16u16.to_le_bytes()).unwrap();
    file.write_all(b"data").unwrap();
    file.write_all(&data_len.to_le_bytes()).unwrap();
    file.write_all(&data).unwrap();
}

pub fn write_tagged_wav(path: &Path, title: &str, artist: &str, album: &str) {
    write_wav(path, 440.0, 0.4);
    // WAV metadata support is limited; scanner falls back to filename when tags are absent.
    let _ = (title, artist, album);
}

pub fn temp_db() -> (tempfile::TempDir, Database) {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(dir.path().join("hedaya.db")).unwrap();
    (dir, db)
}

pub fn sample_track(id: i64, title: &str) -> Track {
    Track {
        id,
        path: format!("/music/{title}.flac"),
        title: title.into(),
        artist: "Artist".into(),
        album: "Album".into(),
        album_artist: "Artist".into(),
        track_number: Some(id),
        disc_number: Some(1),
        duration_ms: 180_000,
        format: "FLAC".into(),
        artwork_path: None,
        file_size: 1000,
        modified_at: 1,
        date_added: 1,
        favorite: false,
        last_played: 0,
    }
}

pub fn fixture_dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

pub fn env_dirs(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let data = root.join("data");
    let cache = root.join("cache");
    let config = root.join("config");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    std::env::set_var("HEDAYA_DATA_DIR", &data);
    std::env::set_var("HEDAYA_CACHE_DIR", &cache);
    std::env::set_var("HEDAYA_CONFIG_DIR", &config);
    (data, cache, config)
}
