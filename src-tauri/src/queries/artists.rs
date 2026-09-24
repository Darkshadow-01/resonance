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

/// Paginated artist list. `limit=None` → no LIMIT (legacy callers).
#[tauri::command]
pub fn get_all_artists(
    limit: Option<u64>,
    offset: Option<u64>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<ArtistRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_all_artists_inner(&conn, limit, offset)
}

pub(crate) fn get_all_artists_inner(
    conn: &rusqlite::Connection,
    limit: Option<u64>,
    offset: Option<u64>,
) -> AppResult<Vec<ArtistRow>> {
    let mut sql = String::from(
        "SELECT id, name, album_count, cover_art, starred FROM artists ORDER BY name COLLATE NOCASE",
    );
    let limit_i64 = limit.map(|v| v as i64).unwrap_or(-1);
    let offset_i64 = offset.map(|v| v as i64).unwrap_or(0);
    if limit.is_some() {
        sql.push_str(" LIMIT ?1");
    }
    if offset.is_some() {
        if limit.is_none() {
            // OFFSET without LIMIT is invalid in SQLite; use large LIMIT
            sql.push_str(" LIMIT -1 OFFSET ?1");
        } else {
            sql.push_str(" OFFSET ?2");
        }
    }
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = Vec::new();
    match (limit.is_some(), offset.is_some()) {
        (true, true) => {
            let mut cursor = stmt.query(rusqlite::params![limit_i64, offset_i64])?;
            while let Some(row) = cursor.next()? {
                rows.push(map_artist(row)?);
            }
        }
        (true, false) => {
            let mut cursor = stmt.query([limit_i64])?;
            while let Some(row) = cursor.next()? {
                rows.push(map_artist(row)?);
            }
        }
        (false, true) => {
            let mut cursor = stmt.query([offset_i64])?;
            while let Some(row) = cursor.next()? {
                rows.push(map_artist(row)?);
            }
        }
        (false, false) => {
            let mut cursor = stmt.query([])?;
            while let Some(row) = cursor.next()? {
                rows.push(map_artist(row)?);
            }
        }
    }
    Ok(rows)
}

#[tauri::command]
pub fn get_artist(artist_id: String, db_state: State<'_, DbState>) -> AppResult<Option<ArtistRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn
        .prepare("SELECT id, name, album_count, cover_art, starred FROM artists WHERE id = ?1")?;
    let mut rows = stmt.query_map([&artist_id], map_artist)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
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
        let rows = get_all_artists_inner(&conn, None, None).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "Björk");
        assert_eq!(rows[1].name, "Radiohead");
    }

    #[test]
    fn get_all_artists_respects_limit_offset() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-1', 'Radiohead');
             INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-2', 'Björk');
             INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-3', 'Aphex Twin');",
        )
        .unwrap();
        let page1 = get_all_artists_inner(&conn, Some(2), Some(0)).unwrap();
        assert_eq!(page1.len(), 2);
        assert_eq!(page1[0].name, "Aphex Twin");
        assert_eq!(page1[1].name, "Björk");
        let page2 = get_all_artists_inner(&conn, Some(2), Some(2)).unwrap();
        assert_eq!(page2.len(), 1);
        assert_eq!(page2[0].name, "Radiohead");
    }

    #[test]
    fn get_all_artists_offset_only_returns_remainder() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-1', 'Radiohead');
             INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-2', 'Björk');
             INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-3', 'Aphex Twin');",
        )
        .unwrap();
        let rows = get_all_artists_inner(&conn, None, Some(2)).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Radiohead");
    }
}
