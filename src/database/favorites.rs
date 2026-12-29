use std::collections::HashSet;

use rusqlite::{params, Connection};

use crate::database::tracks::{self, map_track};
use crate::models::Track;
use crate::utils::time::now_unix;

pub fn set_favorite(conn: &Connection, track_id: i64, favorite: bool) -> anyhow::Result<()> {
    if tracks::get_track(conn, track_id)?.is_none() {
        anyhow::bail!("track {track_id} does not exist");
    }
    if favorite {
        conn.execute(
            "INSERT INTO favorites (track_id, added_at) VALUES (?1, ?2)
             ON CONFLICT(track_id) DO UPDATE SET added_at = favorites.added_at",
            params![track_id, now_unix()],
        )?;
    } else {
        conn.execute(
            "DELETE FROM favorites WHERE track_id = ?1",
            params![track_id],
        )?;
    }
    Ok(())
}

pub fn set_favorites(
    conn: &Connection,
    track_ids: &[i64],
    favorite: bool,
) -> anyhow::Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let mut changed = 0usize;
    for track_id in track_ids {
        let exists: i64 = tx.query_row(
            "SELECT COUNT(*) FROM tracks WHERE id = ?1",
            params![track_id],
            |row| row.get(0),
        )?;
        if exists == 0 {
            continue;
        }
        if favorite {
            changed += tx.execute(
                "INSERT OR IGNORE INTO favorites (track_id, added_at) VALUES (?1, ?2)",
                params![track_id, now_unix()],
            )?;
        } else {
            changed += tx.execute(
                "DELETE FROM favorites WHERE track_id = ?1",
                params![track_id],
            )?;
        }
    }
    tx.commit()?;
    Ok(changed)
}

pub fn is_favorite(conn: &Connection, track_id: i64) -> anyhow::Result<bool> {
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM favorites WHERE track_id = ?1",
        params![track_id],
        |row| row.get(0),
    )?;
    Ok(count > 0)
}

pub fn list_favorites(conn: &Connection) -> anyhow::Result<Vec<Track>> {
    let mut stmt = conn.prepare(
        "SELECT tracks.*, 1 AS favorite
         FROM favorites
         JOIN tracks ON tracks.id = favorites.track_id
         ORDER BY tracks.title COLLATE NOCASE ASC, tracks.artist COLLATE NOCASE ASC",
    )?;
    let rows = stmt.query_map([], map_track)?;
    let mut tracks = Vec::new();
    for row in rows {
        tracks.push(row?);
    }
    Ok(tracks)
}

pub fn count_favorites(conn: &Connection) -> anyhow::Result<i64> {
    let count = conn.query_row("SELECT COUNT(*) FROM favorites", [], |row| row.get(0))?;
    Ok(count)
}

/// Returns the set of favorited track ids for synchronizing cached UI data.
pub fn favorite_ids(conn: &Connection) -> anyhow::Result<HashSet<i64>> {
    let mut stmt = conn.prepare("SELECT track_id FROM favorites")?;
    let rows = stmt.query_map([], |row| row.get::<_, i64>(0))?;
    let mut ids = HashSet::new();
    for row in rows {
        ids.insert(row?);
    }
    Ok(ids)
}
