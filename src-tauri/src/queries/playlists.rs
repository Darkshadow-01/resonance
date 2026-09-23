use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Row;
use serde::Serialize;
use tauri::State;

#[derive(Serialize, Debug)]
pub struct PlaylistRow {
    pub id: String,
    pub name: String,
    pub comment: Option<String>,
    pub owner: Option<String>,
    pub song_count: Option<i32>,
    pub duration: Option<i32>,
    pub created: Option<String>,
    pub cover_art: Option<String>,
}

pub(crate) fn map_playlist(row: &Row) -> rusqlite::Result<PlaylistRow> {
    Ok(PlaylistRow {
        id: row.get(0)?,
        name: row.get(1)?,
        comment: row.get(2)?,
        owner: row.get(3)?,
        song_count: row.get(4)?,
        duration: row.get(5)?,
        created: row.get(6)?,
        cover_art: row.get(7)?,
    })
}

#[tauri::command]
pub fn get_playlists(db_state: State<'_, DbState>) -> AppResult<Vec<PlaylistRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let mut stmt = conn.prepare(
        "SELECT id, name, comment, owner, song_count, duration, created, cover_art FROM playlists ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], map_playlist)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn map_playlist_reads_fields() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO playlists (id, name, comment, owner, song_count) VALUES ('pl-1', 'Favorites', 'My songs', 'admin', 25)",
            [],
        ).unwrap();
        let mut stmt = conn
            .prepare("SELECT id, name, comment, owner, song_count, duration, created, cover_art FROM playlists WHERE id = 'pl-1'")
            .unwrap();
        let row = stmt.query_row([], map_playlist).unwrap();
        assert_eq!(row.id, "pl-1");
        assert_eq!(row.name, "Favorites");
        assert_eq!(row.comment, Some("My songs".into()));
        assert_eq!(row.song_count, Some(25));
    }
}
