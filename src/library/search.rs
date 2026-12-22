use crate::database::tracks::{self, TrackSort};
use crate::database::Database;
use crate::models::Track;

pub fn search_tracks(db: &Database, query: &str, sort: TrackSort) -> anyhow::Result<Vec<Track>> {
    db.with_conn(|conn| tracks::list_tracks(conn, query.trim(), sort))
}
