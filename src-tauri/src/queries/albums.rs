use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Row;
use serde::Serialize;
use tauri::State;

#[derive(Serialize, Debug)]
pub struct AlbumRow {
    pub id: String,
    pub name: String,
    pub artist: String,
    pub artist_id: String,
    pub song_count: Option<i32>,
    pub duration: Option<i32>,
    pub created: Option<String>,
    pub cover_art: Option<String>,
    pub year: Option<i32>,
    pub genre: Option<String>,
    pub starred: Option<String>,
}

pub(crate) fn map_album(row: &Row) -> rusqlite::Result<AlbumRow> {
    Ok(AlbumRow {
        id: row.get(0)?,
        name: row.get(1)?,
        artist: row.get(2)?,
        artist_id: row.get(3)?,
        song_count: row.get(4)?,
        duration: row.get(5)?,
        created: row.get(6)?,
        cover_art: row.get(7)?,
        year: row.get(8)?,
        genre: row.get(9)?,
        starred: row.get(10)?,
    })
}

#[tauri::command]
pub fn get_all_albums(db_state: State<'_, DbState>) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums ORDER BY created DESC",
    )?;
    let rows = stmt
        .query_map([], map_album)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_albums_by_artist(
    artist_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums WHERE artist_id = ?1 ORDER BY year DESC",
    )?;
    let rows = stmt
        .query_map([&artist_id], map_album)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn map_album_reads_fields() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT INTO albums (id, name, artist, artist_id, song_count, year, genre, created, starred)
             VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1', 12, 1997, 'Alt Rock', '2024-01-01', '2024-01-01');",
        ).unwrap();
        let mut stmt = conn
            .prepare("SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred FROM albums WHERE id = 'al-1'")
            .unwrap();
        let row = stmt.query_row([], map_album).unwrap();
        assert_eq!(row.id, "al-1");
        assert_eq!(row.name, "OK Computer");
        assert_eq!(row.artist, "Radiohead");
        assert_eq!(row.year, Some(1997));
        assert_eq!(row.genre, Some("Alt Rock".into()));
    }
}
