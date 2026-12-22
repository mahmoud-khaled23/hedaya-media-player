use rusqlite::{params, Connection, OptionalExtension};

use crate::database::tracks::map_track;
use crate::models::HistoryEntry;
use crate::utils::time::now_unix;

/// Record one playback start. Repeated calls for the same track within a short
/// window are ignored so position updates and duplicate engine events do not
/// create extra history rows.
pub fn record_play(conn: &Connection, track_id: i64) -> anyhow::Result<bool> {
    let exists: i64 = conn.query_row(
        "SELECT COUNT(*) FROM tracks WHERE id = ?1",
        params![track_id],
        |row| row.get(0),
    )?;
    if exists == 0 {
        return Ok(false);
    }

    let now = now_unix();
    let recent: Option<(i64, i64)> = conn
        .query_row(
            "SELECT track_id, played_at FROM playback_history
             ORDER BY id DESC LIMIT 1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((last_id, played_at)) = recent {
        if last_id == track_id && now.saturating_sub(played_at) < 2 {
            return Ok(false);
        }
    }

    conn.execute(
        "INSERT INTO playback_history (track_id, played_at) VALUES (?1, ?2)",
        params![track_id, now],
    )?;
    Ok(true)
}

pub fn recently_played(conn: &Connection, limit: i64) -> anyhow::Result<Vec<HistoryEntry>> {
    let limit = limit.clamp(1, 2000);
    let mut stmt = conn.prepare(
        "SELECT tracks.*,
                EXISTS(SELECT 1 FROM favorites WHERE favorites.track_id = tracks.id) AS favorite,
                MAX(playback_history.played_at) AS last_played,
                MAX(playback_history.id) AS last_play_id,
                COUNT(*) AS play_count
         FROM playback_history
         JOIN tracks ON tracks.id = playback_history.track_id
         GROUP BY tracks.id
         ORDER BY last_played DESC, last_play_id DESC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit], |row| {
        let mut track = map_track(row)?;
        let last_played: i64 = row.get("last_played")?;
        track.last_played = last_played;
        Ok(HistoryEntry {
            track,
            last_played,
            play_count: row.get("play_count")?,
        })
    })?;
    let mut entries = Vec::new();
    for row in rows {
        entries.push(row?);
    }
    Ok(entries)
}

pub fn clear_history(conn: &Connection) -> anyhow::Result<usize> {
    let removed = conn.execute("DELETE FROM playback_history", [])?;
    Ok(removed)
}

pub fn history_count(conn: &Connection) -> anyhow::Result<i64> {
    let count = conn.query_row("SELECT COUNT(*) FROM playback_history", [], |row| {
        row.get(0)
    })?;
    Ok(count)
}
