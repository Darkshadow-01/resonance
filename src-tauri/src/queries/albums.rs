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

const ALBUM_COLS: &str =
    "id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred";

/// Paginated album list. `limit=None` → no LIMIT (legacy callers).
#[tauri::command]
pub fn get_all_albums(
    limit: Option<u64>,
    offset: Option<u64>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_all_albums_inner(&conn, limit, offset)
}

pub(crate) fn get_all_albums_inner(
    conn: &rusqlite::Connection,
    limit: Option<u64>,
    offset: Option<u64>,
) -> AppResult<Vec<AlbumRow>> {
    let mut sql = format!("SELECT {ALBUM_COLS} FROM albums ORDER BY created DESC");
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
                rows.push(map_album(row)?);
            }
        }
        (true, false) => {
            let mut cursor = stmt.query([limit_i64])?;
            while let Some(row) = cursor.next()? {
                rows.push(map_album(row)?);
            }
        }
        (false, true) => {
            let mut cursor = stmt.query([offset_i64])?;
            while let Some(row) = cursor.next()? {
                rows.push(map_album(row)?);
            }
        }
        (false, false) => {
            let mut cursor = stmt.query([])?;
            while let Some(row) = cursor.next()? {
                rows.push(map_album(row)?);
            }
        }
    }
    Ok(rows)
}

const DISCOVER_PICKS_KEY: &str = "discover_picks";
const DISCOVER_PICKS_COUNT: usize = 12;

/// Fisher-Yates shuffle of album IDs, cached in `sync_state` until library re-sync.
#[tauri::command]
pub fn get_discover_picks(db_state: State<'_, DbState>) -> AppResult<Vec<AlbumRow>> {
    // Cache write needs write lock; reads can use reader
    let mut conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_discover_picks_inner(&mut conn)
}

pub(crate) fn get_discover_picks_inner(
    conn: &mut rusqlite::Connection,
) -> AppResult<Vec<AlbumRow>> {
    // Read cache
    let cached: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [DISCOVER_PICKS_KEY],
            |r| r.get(0),
        )
        .ok();

    if let Some(json) = cached {
        if let Ok(ids) = serde_json::from_str::<Vec<String>>(&json) {
            if !ids.is_empty() {
                let albums = load_albums_by_ids(conn, &ids)?;
                if albums.len() == ids.len() {
                    return Ok(albums);
                }
            }
        }
    }

    // Fisher-Yates sample of album IDs
    let mut all_ids: Vec<String> = {
        let mut stmt = conn.prepare("SELECT id FROM albums ORDER BY id")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    if all_ids.is_empty() {
        return Ok(Vec::new());
    }

    let mut rng_state: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0x9E3779B97F4A7C15);
    let take = DISCOVER_PICKS_COUNT.min(all_ids.len());
    for i in 0..take {
        // xorshift64*
        rng_state ^= rng_state << 13;
        rng_state ^= rng_state >> 7;
        rng_state ^= rng_state << 17;
        let j = i + (rng_state as usize) % (all_ids.len() - i);
        all_ids.swap(i, j);
    }
    all_ids.truncate(take);

    // Cache
    let json = serde_json::to_string(&all_ids)
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
        rusqlite::params![DISCOVER_PICKS_KEY, json],
    )?;

    load_albums_by_ids(conn, &all_ids)
}

fn load_albums_by_ids(conn: &rusqlite::Connection, ids: &[String]) -> AppResult<Vec<AlbumRow>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql = format!("SELECT {ALBUM_COLS} FROM albums WHERE id IN ({placeholders})");
    let mut stmt = conn.prepare(&sql)?;
    let params: Vec<&dyn rusqlite::ToSql> =
        ids.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
    let rows = stmt.query_map(params.as_slice(), map_album)?;
    let mut albums = rows.collect::<Result<Vec<_>, _>>()?;
    // Preserve shuffle order
    albums.sort_by_key(|a| ids.iter().position(|id| id == &a.id).unwrap_or(usize::MAX));
    Ok(albums)
}

#[tauri::command]
pub fn get_albums_by_artist(
    artist_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .reader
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

#[derive(Serialize, Debug)]
pub struct GenreCount {
    pub genre: String,
    pub album_count: i64,
}

#[tauri::command]
pub fn get_genres(db_state: State<'_, DbState>) -> AppResult<Vec<GenreCount>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_genres_inner(&conn)
}

pub(crate) fn get_genres_inner(conn: &rusqlite::Connection) -> AppResult<Vec<GenreCount>> {
    let mut stmt = conn.prepare(
        "SELECT genre, COUNT(*) as album_count
         FROM albums WHERE genre IS NOT NULL AND genre != ''
         GROUP BY genre ORDER BY genre COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(GenreCount {
                genre: row.get(0)?,
                album_count: row.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_albums_by_genre(
    genre: String,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_albums_by_genre_inner(&conn, &genre)
}

pub(crate) fn get_albums_by_genre_inner(
    conn: &rusqlite::Connection,
    genre: &str,
) -> AppResult<Vec<AlbumRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums WHERE genre = ?1 ORDER BY created DESC",
    )?;
    let rows = stmt
        .query_map([genre], map_album)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[derive(Serialize, Debug)]
pub struct YearCount {
    pub year: i64,
    pub album_count: i64,
}

#[tauri::command]
pub fn get_years(db_state: State<'_, DbState>) -> AppResult<Vec<YearCount>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_years_inner(&conn)
}

pub(crate) fn get_years_inner(conn: &rusqlite::Connection) -> AppResult<Vec<YearCount>> {
    let mut stmt = conn.prepare(
        "SELECT year, COUNT(*) as album_count
         FROM albums WHERE year IS NOT NULL
         GROUP BY year ORDER BY year DESC",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(YearCount {
                year: row.get(0)?,
                album_count: row.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[tauri::command]
pub fn get_albums_by_year(year: i64, db_state: State<'_, DbState>) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_albums_by_year_inner(&conn, year)
}

pub(crate) fn get_albums_by_year_inner(
    conn: &rusqlite::Connection,
    year: i64,
) -> AppResult<Vec<AlbumRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred
         FROM albums WHERE year = ?1 ORDER BY created DESC",
    )?;
    let rows = stmt
        .query_map([year], map_album)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;

    fn seed(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count, starred) VALUES ('ar-1', 'Radiohead', 9, '2024-01-01');
             INSERT INTO albums (id, name, artist, artist_id, song_count, year, genre, created, starred)
             VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1', 12, 1997, 'Alt Rock', '2024-01-01', '2024-01-01');
             INSERT INTO albums (id, name, artist, artist_id, song_count, year, genre, created)
             VALUES ('al-2', 'Kid A', 'Radiohead', 'ar-1', 10, 2000, 'Alt Rock', '2024-01-02');
             INSERT INTO albums (id, name, artist, artist_id, song_count, year, genre, created)
             VALUES ('al-3', 'Homogenic', 'Björk', 'ar-1', 10, 1997, 'Electronic', '2024-01-03');",
        ).unwrap();
    }

    #[test]
    fn map_album_reads_fields() {
        let conn = db::in_memory_db();
        seed(&conn);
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

    #[test]
    fn get_genres_groups_counts() {
        let conn = db::in_memory_db();
        seed(&conn);
        let genres = get_genres_inner(&conn).unwrap();
        assert_eq!(genres.len(), 2);
        let alt = genres.iter().find(|g| g.genre == "Alt Rock").unwrap();
        assert_eq!(alt.album_count, 2);
        let electronic = genres.iter().find(|g| g.genre == "Electronic").unwrap();
        assert_eq!(electronic.album_count, 1);
    }

    #[test]
    fn get_albums_by_genre_filters() {
        let conn = db::in_memory_db();
        seed(&conn);
        let albums = get_albums_by_genre_inner(&conn, "Electronic").unwrap();
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].name, "Homogenic");
    }

    #[test]
    fn get_years_groups_counts() {
        let conn = db::in_memory_db();
        seed(&conn);
        let years = get_years_inner(&conn).unwrap();
        assert_eq!(years.len(), 2);
        assert_eq!(years[0].year, 2000);
        let y1997 = years.iter().find(|y| y.year == 1997).unwrap();
        assert_eq!(y1997.album_count, 2);
    }

    #[test]
    fn get_albums_by_year_filters() {
        let conn = db::in_memory_db();
        seed(&conn);
        let albums = get_albums_by_year_inner(&conn, 1997).unwrap();
        assert_eq!(albums.len(), 2);
    }

    #[test]
    fn indexes_exist() {
        let conn = db::in_memory_db();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='index' AND name IN ('idx_albums_genre','idx_albums_year','idx_tracks_genre','idx_tracks_year')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 4);
    }

    #[test]
    fn get_all_albums_respects_limit_offset() {
        let conn = db::in_memory_db();
        seed(&conn);
        let page1 = get_all_albums_inner(&conn, Some(2), Some(0)).unwrap();
        assert_eq!(page1.len(), 2);
        let page2 = get_all_albums_inner(&conn, Some(2), Some(2)).unwrap();
        assert_eq!(page2.len(), 1);
        // No overlap
        assert_ne!(page1[0].id, page2[0].id);
        // Full list when no limit
        let all = get_all_albums_inner(&conn, None, None).unwrap();
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn discover_picks_cached_and_shuffled() {
        let mut conn = db::in_memory_db();
        seed(&conn);
        let picks1 = get_discover_picks_inner(&mut conn).unwrap();
        assert_eq!(picks1.len(), 3); // seed has 3 albums
                                     // Cached
        let cached: String = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'discover_picks'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let ids: Vec<String> = serde_json::from_str(&cached).unwrap();
        assert_eq!(ids.len(), 3);
        // Second call returns cache (same set)
        let picks2 = get_discover_picks_inner(&mut conn).unwrap();
        assert_eq!(picks2.len(), 3);
        let mut a: Vec<String> = picks1.iter().map(|p| p.id.clone()).collect();
        let mut b: Vec<String> = picks2.iter().map(|p| p.id.clone()).collect();
        a.sort();
        b.sort();
        assert_eq!(a, b);
    }

    #[test]
    fn discover_picks_empty_library() {
        let mut conn = db::in_memory_db();
        let picks = get_discover_picks_inner(&mut conn).unwrap();
        assert!(picks.is_empty());
    }
}
