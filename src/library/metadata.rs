use std::fs;
use std::path::Path;

use lofty::file::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::Accessor;

use crate::library::artwork;
use crate::models::Track;
use crate::utils::time::now_unix;

pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "wav", "ogg", "oga", "opus", "aac", "m4a", "alac", "mp4",
];

pub fn is_supported_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|s| e.eq_ignore_ascii_case(s))
        })
        .unwrap_or(false)
}

pub fn format_from_path(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_uppercase())
        .unwrap_or_else(|| "UNKNOWN".into())
}

pub fn fallback_title(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("Unknown Title")
        .to_string()
}

pub fn read_track(path: &Path) -> anyhow::Result<Track> {
    let meta = fs::metadata(path)?;
    let modified_at = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let file_size = meta.len() as i64;
    let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let path_str = abs.to_string_lossy().to_string();

    let mut title = fallback_title(&abs);
    let mut artist = String::new();
    let mut album = String::new();
    let mut album_artist = String::new();
    let mut track_number = None;
    let mut disc_number = None;
    let mut duration_ms = 0u64;
    let mut artwork_path = None;
    let mut format = format_from_path(&abs);

    match Probe::open(&abs).and_then(|p| p.read()) {
        Ok(tagged) => {
            duration_ms = tagged.properties().duration().as_millis() as u64;
            if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
                if let Some(value) = tag.title() {
                    if !value.trim().is_empty() {
                        title = value.to_string();
                    }
                }
                if let Some(value) = tag.artist() {
                    artist = value.to_string();
                }
                if let Some(value) = tag.album() {
                    album = value.to_string();
                }
                if let Some(value) = tag.get_string(&lofty::tag::ItemKey::AlbumArtist) {
                    album_artist = value.to_string();
                }
                track_number = tag.track().map(|n| n as i64);
                disc_number = tag.disk().map(|n| n as i64);

                if let Some(picture) = tag.pictures().first() {
                    let key = format!(
                        "{}|{}|{}",
                        album_artist_or(&album_artist, &artist),
                        album,
                        path_str
                    );
                    match artwork::cache_artwork(
                        &key,
                        picture.data(),
                        picture.mime_type().map(|m| m.as_str()),
                    ) {
                        Ok(cached) => artwork_path = Some(cached.to_string_lossy().to_string()),
                        Err(err) => tracing::warn!("artwork cache failed for {path_str}: {err}"),
                    }
                }
            }
            format = format!("{:?}", tagged.file_type()).to_ascii_uppercase();
        }
        Err(err) => {
            tracing::warn!("metadata extraction failed for {}: {err}", abs.display());
        }
    }

    Ok(Track {
        id: 0,
        path: path_str,
        title,
        artist,
        album,
        album_artist,
        track_number,
        disc_number,
        duration_ms,
        format,
        artwork_path,
        file_size,
        modified_at,
        date_added: now_unix(),
        favorite: false,
        last_played: 0,
    })
}

fn album_artist_or<'a>(album_artist: &'a str, artist: &'a str) -> &'a str {
    if album_artist.trim().is_empty() {
        artist
    } else {
        album_artist
    }
}
