use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Row;
use serde::Serialize;
use tauri::State;

#[derive(Serialize, Debug)]
pub struct ArtistRow {
    pub id: String,
    pub name: String,
    pub album_count: Option<i32>,
    pub cover_art: Option<String>,
    pub starred: Option<String>,
}

pub(crate) fn map_artist(row: &Row) -> rusqlite::Result<ArtistRow> {
    Ok(ArtistRow {
        id: row.get(0)?,
        name: row.get(1)?,
        album_count: row.get(2)?,
        cover_art: row.get(3)?,
        starred: row.get(4)?,
    })
}

#[tauri::command]
pub fn get_all_artists(db_state: State<'_, DbState>) -> AppResult<Vec<ArtistRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, album_count, cover_art, starred FROM artists ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], map_artist)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_artist(artist_id: String, db_state: State<'_, DbState>) -> AppResult<Option<ArtistRow>> {
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn
        .prepare("SELECT id, name, album_count, cover_art, starred FROM artists WHERE id = ?1")?;
    let mut rows = stmt.query_map([&artist_id], map_artist)?;
    if let Some(row) = rows.next() {
        Ok(Some(row?))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn map_artist_reads_fields() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01')",
        ).unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT id, name, album_count, cover_art, starred FROM artists WHERE id = 'ar-1'",
            )
            .unwrap();
        let row = stmt.query_row([], map_artist).unwrap();
        assert_eq!(row.id, "ar-1");
        assert_eq!(row.name, "Radiohead");
        assert_eq!(row.album_count, Some(9));
        assert_eq!(row.starred, Some("2024-01-01".into()));
    }

    #[test]
    fn get_all_artists_ordered_by_name() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-2', 'Björk', 5);",
        ).unwrap();
        let mut stmt = conn
            .prepare("SELECT id, name, album_count, cover_art, starred FROM artists ORDER BY name COLLATE NOCASE")
            .unwrap();
        let rows: Vec<ArtistRow> = stmt
            .query_map([], map_artist)
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Björk");
        assert_eq!(rows[1].name, "Radiohead");
    }
}
