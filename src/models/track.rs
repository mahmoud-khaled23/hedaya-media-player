use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: i64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub track_number: Option<i64>,
    pub disc_number: Option<i64>,
    pub duration_ms: u64,
    pub format: String,
    pub artwork_path: Option<String>,
    pub file_size: i64,
    pub modified_at: i64,
    pub date_added: i64,
    #[serde(default)]
    pub favorite: bool,
    #[serde(default)]
    pub last_played: i64,
}

impl Track {
    pub fn display_title(&self) -> &str {
        if self.title.trim().is_empty() {
            &self.path
        } else {
            &self.title
        }
    }

    pub fn display_artist(&self) -> &str {
        if self.artist.trim().is_empty() {
            "Unknown Artist"
        } else {
            &self.artist
        }
    }

    pub fn display_album(&self) -> &str {
        if self.album.trim().is_empty() {
            "Unknown Album"
        } else {
            &self.album
        }
    }

    pub fn album_key(&self) -> String {
        let artist = if self.album_artist.trim().is_empty() {
            self.display_artist()
        } else {
            self.album_artist.as_str()
        };
        format!("{artist} — {}", self.display_album())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Album {
    pub name: String,
    pub artist: String,
    pub artwork_path: Option<String>,
    pub track_count: i64,
    pub year: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artist {
    pub name: String,
    pub album_count: i64,
    pub track_count: i64,
    pub artwork_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HistoryEntry {
    pub track: Track,
    pub last_played: i64,
    pub play_count: i64,
}
