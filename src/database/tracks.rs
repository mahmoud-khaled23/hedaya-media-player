use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{Album, Artist, Track};
use crate::utils::time::now_unix;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackSort {
    Title,
    Artist,
    Album,
    DateAdded,
}

impl TrackSort {
    pub fn as_sql(self) -> &'static str {
        match self {
            TrackSort::Title => "title COLLATE NOCASE ASC, artist COLLATE NOCASE ASC",
            TrackSort::Artist => "artist COLLATE NOCASE ASC, album COLLATE NOCASE ASC, track_number ASC, title COLLATE NOCASE ASC",
            TrackSort::Album => "album COLLATE NOCASE ASC, disc_number ASC, track_number ASC, title COLLATE NOCASE ASC",
            TrackSort::DateAdded => "date_added DESC, title COLLATE NOCASE ASC",
        }
    }

    pub fn from_label(label: &str) -> Self {
        match label {
            "Artist" => TrackSort::Artist,
            "Album" => TrackSort::Album,
            "Date Added" => TrackSort::DateAdded,
            _ => TrackSort::Title,
        }
    }
}

fn map_track(row: &Row<'_>) -> rusqlite::Result<Track> {
    Ok(Track {
        id: row.get("id")?,
        path: row.get("path")?,
        title: row.get("title")?,
        artist: row.get("artist")?,
        album: row.get("album")?,
        album_artist: row.get("album_artist")?,
        track_number: row.get("track_number")?,
        disc_number: row.get("disc_number")?,
        duration_ms: row.get::<_, i64>("duration_ms")? as u64,
        format: row.get("format")?,
        artwork_path: row.get("artwork_path")?,
        file_size: row.get("file_size")?,
        modified_at: row.get("modified_at")?,
        date_added: row.get("date_added")?,
    })
}

pub fn upsert_track(conn: &Connection, track: &Track) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO tracks (
            path, title, artist, album, album_artist, track_number, disc_number,
            duration_ms, format, artwork_path, file_size, modified_at, date_added
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
        ON CONFLICT(path) DO UPDATE SET
            title = excluded.title,
            artist = excluded.artist,
            album = excluded.album,
            album_artist = excluded.album_artist,
            track_number = excluded.track_number,
            disc_number = excluded.disc_number,
            duration_ms = excluded.duration_ms,
            format = excluded.format,
            artwork_path = excluded.artwork_path,
            file_size = excluded.file_size,
            modified_at = excluded.modified_at",
        params![
            track.path,
            track.title,
            track.artist,
            track.album,
            track.album_artist,
            track.track_number,
            track.disc_number,
            track.duration_ms as i64,
            track.format,
            track.artwork_path,
            track.file_size,
            track.modified_at,
            if track.date_added == 0 {
                now_unix()
            } else {
                track.date_added
            },
        ],
    )?;
    let id: i64 = conn.query_row(
        "SELECT id FROM tracks WHERE path = ?1",
        params![track.path],
        |row| row.get(0),
    )?;
    Ok(id)
}

pub fn get_track(conn: &Connection, id: i64) -> anyhow::Result<Option<Track>> {
    let track = conn
        .query_row("SELECT * FROM tracks WHERE id = ?1", params![id], map_track)
        .optional()?;
    Ok(track)
}

pub fn get_track_by_path(conn: &Connection, path: &str) -> anyhow::Result<Option<Track>> {
    let track = conn
        .query_row(
            "SELECT * FROM tracks WHERE path = ?1",
            params![path],
            map_track,
        )
        .optional()?;
    Ok(track)
}

pub fn list_tracks(
    conn: &Connection,
    query: &str,
    sort: TrackSort,
) -> anyhow::Result<Vec<Track>> {
    let sql = format!(
        "SELECT * FROM tracks
         WHERE (?1 = '' OR title LIKE ?2 ESCAPE '\\' OR artist LIKE ?2 ESCAPE '\\'
                OR album LIKE ?2 ESCAPE '\\' OR album_artist LIKE ?2 ESCAPE '\\')
         ORDER BY {}",
        sort.as_sql()
    );
    let like = format!("%{}%", escape_like(query));
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![query, like], map_track)?;
    let mut tracks = Vec::new();
    for row in rows {
        tracks.push(row?);
    }
    Ok(tracks)
}

pub fn tracks_by_ids(conn: &Connection, ids: &[i64]) -> anyhow::Result<Vec<Track>> {
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(track) = get_track(conn, *id)? {
            out.push(track);
        }
    }
    Ok(out)
}

pub fn count_tracks(conn: &Connection) -> anyhow::Result<i64> {
    let count = conn.query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))?;
    Ok(count)
}

pub fn list_albums(conn: &Connection, query: &str) -> anyhow::Result<Vec<Album>> {
    let like = format!("%{}%", escape_like(query));
    let mut stmt = conn.prepare(
        "SELECT
            CASE WHEN album = '' THEN 'Unknown Album' ELSE album END AS album_name,
            CASE
                WHEN album_artist != '' THEN album_artist
                WHEN artist != '' THEN artist
                ELSE 'Unknown Artist'
            END AS album_artist_name,
            MAX(artwork_path) AS artwork_path,
            COUNT(*) AS track_count
         FROM tracks
         WHERE (?1 = '' OR album LIKE ?2 ESCAPE '\\' OR artist LIKE ?2 ESCAPE '\\'
                OR album_artist LIKE ?2 ESCAPE '\\')
         GROUP BY album_name, album_artist_name
         ORDER BY album_artist_name COLLATE NOCASE, album_name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![query, like], |row| {
        Ok(Album {
            name: row.get(0)?,
            artist: row.get(1)?,
            artwork_path: row.get(2)?,
            track_count: row.get(3)?,
            year: None,
        })
    })?;
    let mut albums = Vec::new();
    for row in rows {
        albums.push(row?);
    }
    Ok(albums)
}

pub fn album_tracks(conn: &Connection, album: &str, artist: &str) -> anyhow::Result<Vec<Track>> {
    let album_value = if album == "Unknown Album" { "" } else { album };
    let mut stmt = conn.prepare(
        "SELECT * FROM tracks
         WHERE (CASE WHEN album = '' THEN 'Unknown Album' ELSE album END) = ?1
           AND (
                CASE
                    WHEN album_artist != '' THEN album_artist
                    WHEN artist != '' THEN artist
                    ELSE 'Unknown Artist'
                END
           ) = ?2
         ORDER BY disc_number ASC, track_number ASC, title COLLATE NOCASE ASC",
    )?;
    let rows = stmt.query_map(params![album, artist], map_track)?;
    let mut tracks = Vec::new();
    for row in rows {
        tracks.push(row?);
    }
    let _ = album_value;
    Ok(tracks)
}

pub fn list_artists(conn: &Connection, query: &str) -> anyhow::Result<Vec<Artist>> {
    let like = format!("%{}%", escape_like(query));
    let mut stmt = conn.prepare(
        "SELECT
            CASE
                WHEN album_artist != '' THEN album_artist
                WHEN artist != '' THEN artist
                ELSE 'Unknown Artist'
            END AS artist_name,
            COUNT(DISTINCT CASE WHEN album = '' THEN 'Unknown Album' ELSE album END) AS album_count,
            COUNT(*) AS track_count
         FROM tracks
         WHERE (?1 = '' OR artist LIKE ?2 ESCAPE '\\' OR album_artist LIKE ?2 ESCAPE '\\')
         GROUP BY artist_name
         ORDER BY artist_name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![query, like], |row| {
        Ok(Artist {
            name: row.get(0)?,
            album_count: row.get(1)?,
            track_count: row.get(2)?,
        })
    })?;
    let mut artists = Vec::new();
    for row in rows {
        artists.push(row?);
    }
    Ok(artists)
}

pub fn artist_tracks(conn: &Connection, artist: &str) -> anyhow::Result<Vec<Track>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM tracks
         WHERE (
            CASE
                WHEN album_artist != '' THEN album_artist
                WHEN artist != '' THEN artist
                ELSE 'Unknown Artist'
            END
         ) = ?1
         ORDER BY album COLLATE NOCASE, disc_number ASC, track_number ASC, title COLLATE NOCASE",
    )?;
    let rows = stmt.query_map(params![artist], map_track)?;
    let mut tracks = Vec::new();
    for row in rows {
        tracks.push(row?);
    }
    Ok(tracks)
}

pub fn fingerprint(conn: &Connection, path: &str) -> anyhow::Result<Option<(i64, i64, i64)>> {
    let row = conn
        .query_row(
            "SELECT id, file_size, modified_at FROM tracks WHERE path = ?1",
            params![path],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    Ok(row)
}

pub fn tracks_under_folder(conn: &Connection, folder: &str) -> anyhow::Result<Vec<Track>> {
    let prefix = if folder.ends_with('/') {
        folder.to_string()
    } else {
        format!("{folder}/")
    };
    let mut stmt = conn.prepare("SELECT * FROM tracks WHERE path = ?1 OR path LIKE ?2 ESCAPE '\\'")?;
    let like = format!("{}%", escape_like(&prefix));
    let rows = stmt.query_map(params![folder, like], map_track)?;
    let mut tracks = Vec::new();
    for row in rows {
        tracks.push(row?);
    }
    Ok(tracks)
}

pub fn update_path(conn: &Connection, id: i64, new_path: &str) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE tracks SET path = ?1 WHERE id = ?2",
        params![new_path, id],
    )?;
    Ok(())
}

pub fn delete_track(conn: &Connection, id: i64) -> anyhow::Result<()> {
    conn.execute("DELETE FROM tracks WHERE id = ?1", params![id])?;
    Ok(())
}

pub fn add_folder(conn: &Connection, path: &str) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT OR IGNORE INTO music_folders (path, last_scanned) VALUES (?1, NULL)",
        params![path],
    )?;
    let id = conn.query_row(
        "SELECT id FROM music_folders WHERE path = ?1",
        params![path],
        |row| row.get(0),
    )?;
    Ok(id)
}

pub fn list_folders(conn: &Connection) -> anyhow::Result<Vec<(i64, String, Option<i64>)>> {
    let mut stmt =
        conn.prepare("SELECT id, path, last_scanned FROM music_folders ORDER BY path")?;
    let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    let mut folders = Vec::new();
    for row in rows {
        folders.push(row?);
    }
    Ok(folders)
}

pub fn mark_folder_scanned(conn: &Connection, path: &str) -> anyhow::Result<()> {
    conn.execute(
        "UPDATE music_folders SET last_scanned = ?1 WHERE path = ?2",
        params![now_unix(), path],
    )?;
    Ok(())
}

pub fn remove_folder(conn: &Connection, path: &str) -> anyhow::Result<()> {
    conn.execute("DELETE FROM music_folders WHERE path = ?1", params![path])?;
    Ok(())
}

pub fn get_state(conn: &Connection, key: &str) -> anyhow::Result<Option<String>> {
    let value = conn
        .query_row(
            "SELECT value FROM app_state WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(value)
}

pub fn set_state(conn: &Connection, key: &str, value: &str) -> anyhow::Result<()> {
    conn.execute(
        "INSERT INTO app_state (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
