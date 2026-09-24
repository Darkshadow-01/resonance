use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Row;
use serde::Serialize;
use tauri::State;

#[derive(Serialize, Debug)]
pub struct TrackRow {
    pub id: String,
    pub title: String,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub track: Option<i32>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub cover_art: Option<String>,
    pub size: Option<i32>,
    pub duration: i32,
    pub bit_rate: Option<i32>,
    pub path: Option<String>,
    pub album_id: Option<String>,
    pub artist_id: Option<String>,
    pub starred: Option<String>,
    pub track_gain: Option<f64>,
    pub album_gain: Option<f64>,
    pub track_peak: Option<f64>,
    pub album_peak: Option<f64>,
}

pub(crate) fn map_track(row: &Row) -> rusqlite::Result<TrackRow> {
    Ok(TrackRow {
        id: row.get(0)?,
        title: row.get(1)?,
        album: row.get(2)?,
        artist: row.get(3)?,
        track: row.get(4)?,
        year: row.get(5)?,
        genre: row.get(6)?,
        cover_art: row.get(7)?,
        size: row.get(8)?,
        duration: row.get(9)?,
        bit_rate: row.get(10)?,
        path: row.get(11)?,
        album_id: row.get(12)?,
        artist_id: row.get(13)?,
        starred: row.get(14)?,
        track_gain: row.get(15)?,
        album_gain: row.get(16)?,
        track_peak: row.get(17)?,
        album_peak: row.get(18)?,
    })
}

#[tauri::command]
pub fn get_tracks_by_album(
    album_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<TrackRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_tracks_by_album_inner(&conn, &album_id)
}

pub(crate) fn get_tracks_by_album_inner(
    conn: &rusqlite::Connection,
    album_id: &str,
) -> AppResult<Vec<TrackRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak
         FROM tracks WHERE album_id = ?1 ORDER BY track ASC",
    )?;
    let rows = stmt
        .query_map([album_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_playlist_tracks(
    playlist_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<TrackRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_playlist_tracks_inner(&conn, &playlist_id)
}

pub(crate) fn get_playlist_tracks_inner(
    conn: &rusqlite::Connection,
    playlist_id: &str,
) -> AppResult<Vec<TrackRow>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.title, t.album, t.artist, t.track, t.year, t.genre, t.cover_art,
                t.size, t.duration, t.bit_rate, t.path, t.album_id, t.artist_id, t.starred,
                t.track_gain, t.album_gain, t.track_peak, t.album_peak
         FROM playlist_tracks pt
         JOIN tracks t ON t.id = pt.track_id
         WHERE pt.playlist_id = ?1
         ORDER BY pt.position ASC",
    )?;
    let rows = stmt
        .query_map([playlist_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    fn seed_tracks(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-2', 'Björk', 5);
             INSERT OR IGNORE INTO albums (id, name, artist, artist_id, song_count, year, genre, created, starred)
             VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1', 12, 1997, 'Alt Rock', '2024-01-01', '2024-01-01');
             INSERT INTO tracks (id, title, album, artist, track, duration, album_id, artist_id, starred)
             VALUES ('tr-1', 'Paranoid Android', 'OK Computer', 'Radiohead', 2, 382, 'al-1', 'ar-1', '2024-01-01');
             INSERT INTO tracks (id, title, album, artist, track, duration, album_id, artist_id)
             VALUES ('tr-2', 'Let Down', 'OK Computer', 'Radiohead', 5, 298, 'al-1', 'ar-1');",
        ).unwrap();
    }

    #[test]
    fn map_track_reads_fields() {
        let conn = db::in_memory_db();
        seed_tracks(&conn);
        let mut stmt = conn
            .prepare("SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak FROM tracks WHERE id = 'tr-1'")
            .unwrap();
        let row = stmt.query_row([], map_track).unwrap();
        assert_eq!(row.id, "tr-1");
        assert_eq!(row.title, "Paranoid Android");
        assert_eq!(row.duration, 382);
        assert_eq!(row.track, Some(2));
    }

    #[test]
    fn get_tracks_by_album_ordered_by_track() {
        let conn = db::in_memory_db();
        seed_tracks(&conn);
        let rows = get_tracks_by_album_inner(&conn, "al-1").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Paranoid Android");
        assert_eq!(rows[1].title, "Let Down");
    }

    #[test]
    fn get_playlist_tracks_ordered_by_position() {
        let conn = db::in_memory_db();
        seed_tracks(&conn);
        conn.execute_batch(
            "INSERT INTO playlists (id, name) VALUES ('pl-1', 'Favorites');
             INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'tr-2', 0);
             INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'tr-1', 1);",
        ).unwrap();
        let rows = get_playlist_tracks_inner(&conn, "pl-1").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Let Down");
        assert_eq!(rows[1].title, "Paranoid Android");
    }
}
