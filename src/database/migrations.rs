use rusqlite::Connection;

const MIGRATION_V1: &str = r#"
    CREATE TABLE IF NOT EXISTS tracks (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        path TEXT NOT NULL UNIQUE,
        title TEXT NOT NULL,
        artist TEXT NOT NULL DEFAULT '',
        album TEXT NOT NULL DEFAULT '',
        album_artist TEXT NOT NULL DEFAULT '',
        track_number INTEGER,
        disc_number INTEGER,
        duration_ms INTEGER NOT NULL DEFAULT 0,
        format TEXT NOT NULL DEFAULT '',
        artwork_path TEXT,
        file_size INTEGER NOT NULL DEFAULT 0,
        modified_at INTEGER NOT NULL DEFAULT 0,
        date_added INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS playlists (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        created_at INTEGER NOT NULL,
        updated_at INTEGER NOT NULL
    );

    CREATE TABLE IF NOT EXISTS playlist_tracks (
        playlist_id INTEGER NOT NULL,
        track_id INTEGER NOT NULL,
        position INTEGER NOT NULL,
        PRIMARY KEY (playlist_id, track_id),
        FOREIGN KEY (playlist_id) REFERENCES playlists(id) ON DELETE CASCADE,
        FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS music_folders (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        path TEXT NOT NULL UNIQUE,
        last_scanned INTEGER
    );

    CREATE TABLE IF NOT EXISTS app_state (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE INDEX IF NOT EXISTS idx_tracks_title ON tracks(title);
    CREATE INDEX IF NOT EXISTS idx_tracks_artist ON tracks(artist);
    CREATE INDEX IF NOT EXISTS idx_tracks_album ON tracks(album);
    CREATE INDEX IF NOT EXISTS idx_tracks_album_artist ON tracks(album_artist);
    CREATE INDEX IF NOT EXISTS idx_tracks_date_added ON tracks(date_added);
    CREATE INDEX IF NOT EXISTS idx_playlist_tracks_pos ON playlist_tracks(playlist_id, position);
"#;

const MIGRATION_V2: &str = r#"
    ALTER TABLE tracks ADD COLUMN search_text TEXT NOT NULL DEFAULT '';

    CREATE TABLE IF NOT EXISTS favorites (
        track_id INTEGER PRIMARY KEY,
        added_at INTEGER NOT NULL,
        FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS playback_history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        track_id INTEGER NOT NULL,
        played_at INTEGER NOT NULL,
        FOREIGN KEY (track_id) REFERENCES tracks(id) ON DELETE CASCADE
    );

    CREATE TABLE IF NOT EXISTS library_exclusions (
        path TEXT PRIMARY KEY,
        excluded_at INTEGER NOT NULL
    );

    CREATE INDEX IF NOT EXISTS idx_tracks_search ON tracks(search_text);
    CREATE INDEX IF NOT EXISTS idx_favorites_added ON favorites(added_at);
    CREATE INDEX IF NOT EXISTS idx_history_played ON playback_history(played_at);
    CREATE INDEX IF NOT EXISTS idx_history_track_played ON playback_history(track_id, played_at);
"#;

pub fn migrate(conn: &Connection) -> anyhow::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            applied_at INTEGER NOT NULL
        );",
    )?;

    let current: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;

    for version in 1..=2 {
        if version <= current {
            continue;
        }
        let tx = conn.unchecked_transaction()?;
        match version {
            1 => tx.execute_batch(MIGRATION_V1)?,
            2 => {
                tx.execute_batch(MIGRATION_V2)?;
                backfill_search_text(&tx)?;
            }
            _ => unreachable!(),
        }
        tx.execute(
            "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, strftime('%s','now'))",
            [version],
        )?;
        tx.commit()?;
        tracing::info!("applied database migration {version}");
    }
    Ok(())
}

pub fn fold_search(input: &str) -> String {
    input.trim().to_lowercase()
}

pub fn search_text_for(title: &str, artist: &str, album: &str, album_artist: &str) -> String {
    fold_search(&format!("{title} {artist} {album} {album_artist}"))
}

fn backfill_search_text(conn: &Connection) -> anyhow::Result<()> {
    let mut stmt = conn.prepare(
        "SELECT id, title, artist, album, album_artist FROM tracks",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut updates = Vec::new();
    for row in rows {
        updates.push(row?);
    }
    drop(stmt);
    for (id, title, artist, album, album_artist) in updates {
        let search_text = search_text_for(&title, &artist, &album, &album_artist);
        conn.execute(
            "UPDATE tracks SET search_text = ?1 WHERE id = ?2",
            rusqlite::params![search_text, id],
        )?;
    }
    Ok(())
}

pub fn schema_version(conn: &Connection) -> anyhow::Result<i64> {
    let version = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |row| row.get(0),
    )?;
    Ok(version)
}
