use crate::database::playlists;
use crate::database::tracks::{self, TrackSort};
use crate::database::Database;
use crate::models::{Album, Artist, Playlist, Track};

#[derive(Debug, Clone, Default)]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

impl SearchResults {
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
            && self.albums.is_empty()
            && self.artists.is_empty()
            && self.playlists.is_empty()
    }
}

pub fn search_tracks(db: &Database, query: &str, sort: TrackSort) -> anyhow::Result<Vec<Track>> {
    db.with_conn(|conn| tracks::list_tracks(conn, query.trim(), sort))
}

pub fn search_all(db: &Database, query: &str) -> anyhow::Result<SearchResults> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(SearchResults::default());
    }
    db.with_conn(|conn| {
        Ok(SearchResults {
            tracks: tracks::list_tracks_limited(conn, query, TrackSort::Title, Some(200))?,
            albums: tracks::list_albums(conn, query)?,
            artists: tracks::list_artists(conn, query)?,
            playlists: playlists::search_playlists(conn, query)?,
        })
    })
}
