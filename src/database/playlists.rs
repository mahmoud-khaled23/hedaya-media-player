use rusqlite::{params, Connection, OptionalExtension};

use crate::database::migrations::fold_search;
use crate::database::tracks;
use crate::models::{Playlist, Track};
use crate::utils::time::now_unix;

fn map_playlist(row: &rusqlite::Row<'_>) -> rusqlite::Result<Playlist> {
    Ok(Playlist {
        id: row.get(0)?,
        name: row.get(1)?,
        created_at: row.get(2)?,
        updated_at: row.get(3)?,
        track_count: row.get(4)?,
    })
}

pub fn create_playlist(conn: &Connection, name: &str) -> anyhow::Result<i64> {
    let now = now_unix();
    conn.execute(
        "INSERT INTO playlists (name, created_at, updated_at) VALUES (?1, ?2, ?3)",
        params![name, now, now],
    )?;
    Ok(conn.last_insert_rowid())
}

pub fn rename_playlist(conn: &Connection, id: i64, name: &str) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE playlists SET name = ?1, updated_at = ?2 WHERE id = ?3",
        params![name, now_unix(), id],
    )?;
    Ok(())
}

pub fn delete_playlist(conn: &Connection, id: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM playlists WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn list_playlists(conn: &Connection) -> anyhow::Result<Vec<Playlist>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.created_at, p.updated_at, COUNT(pt.track_id) AS track_count
         FROM playlists p
         LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id
         GROUP BY p.id
         ORDER BY p.name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], map_playlist)?;
    let mut playlists = Vec::new();
    for row in rows {
        playlists.push(row?);
    }
    Ok(playlists)
}

pub fn search_playlists(conn: &Connection, query: &str) -> anyhow::Result<Vec<Playlist>> {
    let folded = fold_search(query);
    let playlists = list_playlists(conn)?;
    if folded.is_empty() {
        return Ok(playlists);
    }
    Ok(playlists
        .into_iter()
        .filter(|playlist| fold_search(&playlist.name).contains(&folded))
        .collect())
}

pub fn add_tracks(conn: &Connection, playlist_id: i64, track_ids: &[i64]) -> anyhow::Result<usize> {
    let mut added = 0usize;
    for track_id in track_ids {
        let before = playlist_tracks(conn, playlist_id)?.len();
        add_track(conn, playlist_id, *track_id)?;
        let after = playlist_tracks(conn, playlist_id)?.len();
        if after > before {
            added += 1;
        }
    }
    Ok(added)
}

pub fn get_playlist(conn: &Connection, id: i64) -> anyhow::Result<Option<Playlist>> {
    let playlist = conn
        .query_row(
            "SELECT p.id, p.name, p.created_at, p.updated_at, COUNT(pt.track_id)
             FROM playlists p
             LEFT JOIN playlist_tracks pt ON pt.playlist_id = p.id
             WHERE p.id = ?1
             GROUP BY p.id",
            params![id],
            map_playlist,
        )
        .optional()?;
    Ok(playlist)
}

pub fn playlist_tracks(conn: &Connection, playlist_id: i64) -> anyhow::Result<Vec<Track>> {
    let mut stmt = conn.prepare(
        "SELECT t.*, EXISTS(
            SELECT 1 FROM favorites WHERE favorites.track_id = t.id
         ) AS favorite
         FROM playlist_tracks pt
         JOIN tracks t ON t.id = pt.track_id
         WHERE pt.playlist_id = ?1
         ORDER BY pt.position ASC",
    )?;
    let rows = stmt.query_map(params![playlist_id], tracks::map_track)?;
    let mut tracks = Vec::new();
    for row in rows {
        tracks.push(row?);
    }
    Ok(tracks)
}

pub fn add_track(conn: &Connection, playlist_id: i64, track_id: i64) -> anyhow::Result<()> {
    if tracks::get_track(conn, track_id)?.is_none() {
        anyhow::bail!("track {track_id} does not exist");
    }
    let next_pos: i64 = conn.query_row(
        "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
        params![playlist_id],
        |row| row.get(0),
    )?;
    conn.execute(
        "INSERT OR IGNORE INTO playlist_tracks (playlist_id, track_id, position)
         VALUES (?1, ?2, ?3)",
        params![playlist_id, track_id, next_pos],
    )?;
    touch(conn, playlist_id)?;
    Ok(())
}

pub fn remove_track(conn: &Connection, playlist_id: i64, track_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
        params![playlist_id, track_id],
    )?;
    reindex(conn, playlist_id)?;
    touch(conn, playlist_id)?;
    Ok(())
}

pub fn reorder(conn: &Connection, playlist_id: i64, track_ids: &[i64]) -> anyhow::Result<()> {
    let tx = conn.unchecked_transaction()?;
    for (pos, track_id) in track_ids.iter().enumerate() {
        tx.execute(
            "UPDATE playlist_tracks SET position = ?1 WHERE playlist_id = ?2 AND track_id = ?3",
            params![pos as i64, playlist_id, track_id],
        )?;
    }
    tx.execute(
        "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
        params![now_unix(), playlist_id],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn move_track(
    conn: &Connection,
    playlist_id: i64,
    track_id: i64,
    delta: i64,
) -> anyhow::Result<()> {
    let tracks = playlist_tracks(conn, playlist_id)?;
    let Some(index) = tracks.iter().position(|t| t.id == track_id) else {
        anyhow::bail!("track is not in playlist");
    };
    let new_index = (index as i64 + delta).clamp(0, tracks.len().saturating_sub(1) as i64) as usize;
    if new_index == index {
        return Ok(());
    }
    let mut ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
    let id = ids.remove(index);
    ids.insert(new_index, id);
    reorder(conn, playlist_id, &ids)
}

fn reindex(conn: &Connection, playlist_id: i64) -> anyhow::Result<()> {
    let tracks = playlist_tracks(conn, playlist_id)?;
    let ids: Vec<i64> = tracks.iter().map(|t| t.id).collect();
    reorder(conn, playlist_id, &ids)
}

fn touch(conn: &Connection, playlist_id: i64) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
        params![now_unix(), playlist_id],
    )?;
    Ok(())
}
