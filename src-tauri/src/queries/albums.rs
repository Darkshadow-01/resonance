use super::sort::{order_by, ALBUM_KEYS, ARTIST_ALBUM_KEYS};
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
    /// Ticket 35: 1..=5 server rating, `NULL` = unrated (rating 0 clears).
    pub rating: Option<i32>,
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
        rating: row.get(11)?,
    })
}

const ALBUM_COLS: &str =
    "id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred, rating";

/// Default order of the library-wide album list: newest server timestamp
/// first, ties broken by reverse insertion order (`rowid`) so offset pages
/// can't dup/skip. Matches the frontend's `ALBUM_SORT_DEFAULT`
/// (`added desc`).
pub(crate) const ALBUMS_DEFAULT_ORDER: &str = "created DESC, rowid DESC";

/// Page SQL for one server's album list. `order` is an allowlisted body from
/// [`order_by`] (or [`ALBUMS_DEFAULT_ORDER`]) — never caller text.
pub(crate) fn albums_page_sql(order: &str) -> String {
    format!(
        "SELECT {ALBUM_COLS} FROM albums WHERE server_id = ?1
         ORDER BY {order} LIMIT ?2 OFFSET ?3"
    )
}

/// Paginated album list. `limit=None` → `LIST_PAGE_DEFAULT` (100), clamped
/// to `LIST_PAGE_MAX` (500): the full library never crosses the command
/// boundary in one call, and callers page with `offset`.
///
/// `sort_by` / `sort_dir` are allowlisted server-side (ticket 31): unknown
/// values are rejected before any SQL is built.
#[tauri::command]
pub async fn get_all_albums(
    limit: Option<u64>,
    offset: Option<u64>,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_all_albums_inner(
        &conn,
        &sid,
        limit,
        offset,
        sort_by.as_deref(),
        sort_dir.as_deref(),
    )
}

pub(crate) fn get_all_albums_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    limit: Option<u64>,
    offset: Option<u64>,
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
) -> AppResult<Vec<AlbumRow>> {
    let limit = limit
        .unwrap_or(super::LIST_PAGE_DEFAULT)
        .clamp(1, super::LIST_PAGE_MAX);
    let offset = offset.unwrap_or(0).min(i64::MAX as u64);
    let order =
        order_by(ALBUM_KEYS, sort_by, sort_dir)?.unwrap_or_else(|| ALBUMS_DEFAULT_ORDER.into());
    let sql = albums_page_sql(&order);
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query(rusqlite::params![server_id, limit as i64, offset as i64])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(map_album(row)?);
    }
    Ok(out)
}

/// Single album by id (album detail page — avoids full-library scan).
#[tauri::command]
pub async fn get_album_by_id(
    album_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Option<AlbumRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_album_by_id_inner(&conn, &sid, &album_id)
}

pub(crate) fn get_album_by_id_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    album_id: &str,
) -> AppResult<Option<AlbumRow>> {
    let sql = format!("SELECT {ALBUM_COLS} FROM albums WHERE server_id = ?1 AND id = ?2");
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query_map(rusqlite::params![server_id, album_id], map_album)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

const DISCOVER_PICKS_KEY: &str = "discover_picks";
const DISCOVER_PICKS_COUNT: usize = 12;

/// Fisher-Yates shuffle of album IDs, cached in `sync_state` until library re-sync.
#[tauri::command]
pub async fn get_discover_picks(db_state: State<'_, DbState>) -> AppResult<Vec<AlbumRow>> {
    // Cache write needs write lock; reads can use reader. Async (ticket 13):
    // Fisher-Yates over a partition used to run on the main thread.
    let mut conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_discover_picks_inner(&mut conn, &sid)
}

pub(crate) fn get_discover_picks_inner(
    conn: &mut rusqlite::Connection,
    server_id: &str,
) -> AppResult<Vec<AlbumRow>> {
    // Read cache (scoped per server)
    let cached: Option<String> = conn
        .query_row(
            "SELECT value FROM sync_state WHERE server_id = ?1 AND key = ?2",
            rusqlite::params![server_id, DISCOVER_PICKS_KEY],
            |r| r.get(0),
        )
        .ok();

    if let Some(json) = cached {
        if let Ok(ids) = serde_json::from_str::<Vec<String>>(&json) {
            if !ids.is_empty() {
                let albums = load_albums_by_ids(conn, server_id, &ids)?;
                if albums.len() == ids.len() {
                    return Ok(albums);
                }
            }
        }
    }

    // Fisher-Yates sample of album IDs
    let mut all_ids: Vec<String> = {
        let mut stmt = conn.prepare("SELECT id FROM albums WHERE server_id = ?1 ORDER BY id")?;
        let rows = stmt.query_map([server_id], |r| r.get::<_, String>(0))?;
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
        "INSERT OR REPLACE INTO sync_state (server_id, key, value) VALUES (?1, ?2, ?3)",
        rusqlite::params![server_id, DISCOVER_PICKS_KEY, json],
    )?;

    load_albums_by_ids(conn, server_id, &all_ids)
}

fn load_albums_by_ids(
    conn: &rusqlite::Connection,
    server_id: &str,
    ids: &[String],
) -> AppResult<Vec<AlbumRow>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
    let sql =
        format!("SELECT {ALBUM_COLS} FROM albums WHERE server_id = ?1 AND id IN ({placeholders})");
    let mut stmt = conn.prepare(&sql)?;
    let mut params: Vec<&dyn rusqlite::ToSql> = vec![&server_id];
    params.extend(ids.iter().map(|id| id as &dyn rusqlite::ToSql));
    let rows = stmt.query_map(params.as_slice(), map_album)?;
    let mut albums = rows.collect::<Result<Vec<_>, _>>()?;
    // Preserve shuffle order
    albums.sort_by_key(|a| ids.iter().position(|id| id == &a.id).unwrap_or(usize::MAX));
    Ok(albums)
}

/// Default order of a per-artist album list: newest year first (matches the
/// frontend's `ARTIST_ALBUMS_SORT_DEFAULT`, `year desc`). The tie rides
/// `idx_albums_server_artist (server_id, artist_id, year)`.
pub(crate) const ARTIST_ALBUMS_DEFAULT_ORDER: &str = "year DESC";

/// One artist's albums, optionally re-sorted (allowlisted — ticket 31).
#[tauri::command]
pub async fn get_albums_by_artist(
    artist_id: String,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<AlbumRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_albums_by_artist_inner(
        &conn,
        &sid,
        &artist_id,
        sort_by.as_deref(),
        sort_dir.as_deref(),
    )
}

pub(crate) fn artist_albums_sql(order: &str) -> String {
    format!(
        "SELECT {ALBUM_COLS} FROM albums WHERE server_id = ?1 AND artist_id = ?2
         ORDER BY {order}"
    )
}

pub(crate) fn get_albums_by_artist_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    artist_id: &str,
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
) -> AppResult<Vec<AlbumRow>> {
    let order = order_by(ARTIST_ALBUM_KEYS, sort_by, sort_dir)?
        .unwrap_or_else(|| ARTIST_ALBUMS_DEFAULT_ORDER.into());
    let sql = artist_albums_sql(&order);
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(rusqlite::params![server_id, artist_id], map_album)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[derive(Serialize, Debug)]
pub struct GenreCount {
    pub genre: String,
    pub album_count: i64,
}

#[tauri::command]
pub async fn get_genres(db_state: State<'_, DbState>) -> AppResult<Vec<GenreCount>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_genres_inner(&conn, &sid)
}

pub(crate) fn get_genres_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
) -> AppResult<Vec<GenreCount>> {
    let mut stmt = conn.prepare(
        "SELECT genre, COUNT(*) as album_count
         FROM albums WHERE server_id = ?1 AND genre IS NOT NULL AND genre != ''
         GROUP BY genre ORDER BY genre COLLATE NOCASE",
    )?;
    let rows = stmt
        .query_map([server_id], |row| {
            Ok(GenreCount {
                genre: row.get(0)?,
                album_count: row.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Default page for callers that don't ask for one — matches the frontend's
/// `PAGE_SIZE`, so an unbounded call can no longer happen by accident.
pub const ALBUM_PAGE_DEFAULT: u64 = 60;
/// Hard cap per IPC round trip. Even a hostile/broken caller cannot pull an
/// entire large library over the command boundary in one call.
pub const ALBUM_PAGE_MAX: u64 = 200;

/// One bounded page of albums plus a next-page signal.
#[derive(Serialize, Debug)]
pub struct AlbumPage {
    pub albums: Vec<AlbumRow>,
    /// True when more rows exist beyond this page (the reader fetches
    /// `limit + 1` rows internally, so the signal is exact — never inferred
    /// from `albums.len()`).
    pub has_more: bool,
    /// Opaque keyset cursor for the next page — the `(created, rowid)` of
    /// this page's last row. Present iff `has_more`; pass it back as
    /// `cursor` to fetch the following page without OFFSET drift (stable
    /// under `created` ties and concurrent inserts).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_cursor: Option<String>,
}

/// Opaque keyset cursor: JSON `[created, rowid]` of the page's last row.
/// `created` is optional because albums without a server timestamp sort
/// last under `created DESC` — the cursor must address that tail too.
fn encode_album_cursor(created: &Option<String>, rowid: i64) -> String {
    serde_json::to_string(&(created, rowid)).unwrap_or_default()
}

fn decode_album_cursor(cursor: &str) -> AppResult<(Option<String>, i64)> {
    serde_json::from_str(cursor)
        .map_err(|e| crate::error::AppError::System(format!("invalid album cursor: {e}")))
}

/// Resolve the effective `(limit, offset)` for a bounded album page.
/// `limit` is clamped to `[1, ALBUM_PAGE_MAX]`; `offset` defaults to 0 and is
/// clamped to `i64::MAX` so the bind never wraps negative (SQLite would read
/// a negative `OFFSET` as `OFFSET 0` and silently re-serve page one).
fn clamp_album_page(limit: Option<u64>, offset: Option<u64>) -> (u64, u64) {
    let limit = limit.unwrap_or(ALBUM_PAGE_DEFAULT).clamp(1, ALBUM_PAGE_MAX);
    let offset = offset.unwrap_or(0).min(i64::MAX as u64);
    (limit, offset)
}

/// Keyset page SQL for a genre/year partition (`partition_col` is always the
/// internal literal `"genre"` or `"year"` — never user input).
///
/// The predicate is written so one fixed placeholder set covers both cursor
/// shapes: `?3 IS NULL` means the cursor sits in the `created IS NULL` tail
/// (only lower-rowid NULL rows remain), otherwise everything still to come in
/// `created DESC, rowid DESC` order: lower `created`, same-created lower
/// rowid, or any NULL-`created` row (NULLs sort last under DESC). `rowid` is
/// selected as column 12 purely to mint the next cursor; `map_album` reads
/// 0..11.
fn partition_cursor_sql(partition_col: &str) -> String {
    format!(
        "SELECT {ALBUM_COLS}, rowid FROM albums
         WHERE server_id = ?1 AND {partition_col} = ?2
           AND ( (?3 IS NULL AND created IS NULL AND rowid < ?4)
              OR (?3 IS NOT NULL AND (created IS NULL
                                   OR created < ?3
                                   OR (created = ?3 AND rowid < ?4))) )
         ORDER BY created DESC, rowid DESC
         LIMIT ?5"
    )
}

/// Shared bounded-page reader: `sql` must end in `LIMIT ?n [OFFSET ?m]` and
/// `params` must bind `page_limit + 1` as the row cap; the extra row (when
/// present) is dropped and reported as `has_more`. `sql` must also select
/// `rowid` as column 12 so the next keyset cursor can be minted.
fn fetch_album_page<P: rusqlite::Params>(
    conn: &rusqlite::Connection,
    sql: &str,
    params: P,
    page_limit: u64,
) -> AppResult<AlbumPage> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query(params)?;
    let mut albums = Vec::new();
    let mut rowids: Vec<i64> = Vec::new();
    while let Some(row) = rows.next()? {
        rowids.push(row.get(12)?);
        albums.push(map_album(row)?);
    }
    let has_more = albums.len() as u64 > page_limit;
    if has_more {
        albums.pop();
        rowids.pop();
    }
    // Cursor points at the last KEPT row; absent on the final page.
    let next_cursor = if has_more {
        albums
            .last()
            .zip(rowids.last())
            .map(|(album, &rowid)| encode_album_cursor(&album.created, rowid))
    } else {
        None
    };
    Ok(AlbumPage {
        albums,
        has_more,
        next_cursor,
    })
}

/// ORDER BY `created DESC, rowid DESC` over the genre partition; the sort
/// rides `idx_albums_server_genre_created` (see db.rs SCHEMA) — the rowid
/// tie-break is exactly the index's reverse leaf order, so no temp b-tree.
/// `rowid` (column 12) feeds the next keyset cursor.
pub(crate) const ALBUMS_BY_GENRE_SQL: &str =
    "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred, rating, rowid
     FROM albums WHERE server_id = ?1 AND genre = ?2 ORDER BY created DESC, rowid DESC LIMIT ?3 OFFSET ?4";

pub(crate) const ALBUMS_BY_YEAR_SQL: &str =
    "SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred, rating, rowid
     FROM albums WHERE server_id = ?1 AND year = ?2 ORDER BY created DESC, rowid DESC LIMIT ?3 OFFSET ?4";

/// One page of a genre partition. `cursor` (from a previous page's
/// `next_cursor`) wins over `offset` when present — keyset paging is stable
/// under `created` ties; `offset` remains for existing callers.
#[tauri::command]
pub async fn get_albums_by_genre(
    genre: String,
    limit: Option<u64>,
    offset: Option<u64>,
    cursor: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<AlbumPage> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_albums_by_genre_inner(&conn, &sid, &genre, limit, offset, cursor.as_deref())
}

pub(crate) fn get_albums_by_genre_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    genre: &str,
    limit: Option<u64>,
    offset: Option<u64>,
    cursor: Option<&str>,
) -> AppResult<AlbumPage> {
    match cursor {
        Some(cursor) => {
            let (created, rowid) = decode_album_cursor(cursor)?;
            let (limit, _) = clamp_album_page(limit, None);
            fetch_album_page(
                conn,
                &partition_cursor_sql("genre"),
                rusqlite::params![server_id, genre, created, rowid, (limit + 1) as i64],
                limit,
            )
        }
        None => {
            let (limit, offset) = clamp_album_page(limit, offset);
            fetch_album_page(
                conn,
                ALBUMS_BY_GENRE_SQL,
                rusqlite::params![server_id, genre, (limit + 1) as i64, offset as i64],
                limit,
            )
        }
    }
}

#[derive(Serialize, Debug)]
pub struct YearCount {
    pub year: i64,
    pub album_count: i64,
}

#[tauri::command]
pub async fn get_years(db_state: State<'_, DbState>) -> AppResult<Vec<YearCount>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_years_inner(&conn, &sid)
}

pub(crate) fn get_years_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
) -> AppResult<Vec<YearCount>> {
    let mut stmt = conn.prepare(
        "SELECT year, COUNT(*) as album_count
         FROM albums WHERE server_id = ?1 AND year IS NOT NULL
         GROUP BY year ORDER BY year DESC",
    )?;
    let rows = stmt
        .query_map([server_id], |row| {
            Ok(YearCount {
                year: row.get(0)?,
                album_count: row.get(1)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// One page of a year partition. `cursor` wins over `offset` when present
/// (see `get_albums_by_genre`).
#[tauri::command]
pub async fn get_albums_by_year(
    year: i64,
    limit: Option<u64>,
    offset: Option<u64>,
    cursor: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<AlbumPage> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_albums_by_year_inner(&conn, &sid, year, limit, offset, cursor.as_deref())
}

pub(crate) fn get_albums_by_year_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    year: i64,
    limit: Option<u64>,
    offset: Option<u64>,
    cursor: Option<&str>,
) -> AppResult<AlbumPage> {
    match cursor {
        Some(cursor) => {
            let (created, rowid) = decode_album_cursor(cursor)?;
            let (limit, _) = clamp_album_page(limit, None);
            fetch_album_page(
                conn,
                &partition_cursor_sql("year"),
                rusqlite::params![server_id, year, created, rowid, (limit + 1) as i64],
                limit,
            )
        }
        None => {
            let (limit, offset) = clamp_album_page(limit, offset);
            fetch_album_page(
                conn,
                ALBUMS_BY_YEAR_SQL,
                rusqlite::params![server_id, year, (limit + 1) as i64, offset as i64],
                limit,
            )
        }
    }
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
            .prepare("SELECT id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred, rating FROM albums WHERE id = 'al-1'")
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
        let genres = get_genres_inner(&conn, "").unwrap();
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
        let page = get_albums_by_genre_inner(&conn, "", "Electronic", None, None, None).unwrap();
        assert_eq!(page.albums.len(), 1);
        assert_eq!(page.albums[0].name, "Homogenic");
        assert!(!page.has_more);
    }

    #[test]
    fn get_years_groups_counts() {
        let conn = db::in_memory_db();
        seed(&conn);
        let years = get_years_inner(&conn, "").unwrap();
        assert_eq!(years.len(), 2);
        assert_eq!(years[0].year, 2000);
        let y1997 = years.iter().find(|y| y.year == 1997).unwrap();
        assert_eq!(y1997.album_count, 2);
    }

    #[test]
    fn get_albums_by_year_filters() {
        let conn = db::in_memory_db();
        seed(&conn);
        let page = get_albums_by_year_inner(&conn, "", 1997, None, None, None).unwrap();
        assert_eq!(page.albums.len(), 2);
        assert!(!page.has_more);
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
    fn get_album_by_id_returns_row_or_none() {
        let conn = db::in_memory_db();
        seed(&conn);
        let row = get_album_by_id_inner(&conn, "", "al-1").unwrap().unwrap();
        assert_eq!(row.name, "OK Computer");
        assert!(get_album_by_id_inner(&conn, "", "missing")
            .unwrap()
            .is_none());
    }

    #[test]
    fn get_all_albums_respects_limit_offset() {
        let conn = db::in_memory_db();
        seed(&conn);
        let page1 = get_all_albums_inner(&conn, "", Some(2), Some(0), None, None).unwrap();
        assert_eq!(page1.len(), 2);
        let page2 = get_all_albums_inner(&conn, "", Some(2), Some(2), None, None).unwrap();
        assert_eq!(page2.len(), 1);
        // No overlap
        assert_ne!(page1[0].id, page2[0].id);
        // Default limit (LIST_PAGE_DEFAULT=100) — small fixture returns all
        let all = get_all_albums_inner(&conn, "", None, None, None, None).unwrap();
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn discover_picks_cached_and_shuffled() {
        let mut conn = db::in_memory_db();
        seed(&conn);
        let picks1 = get_discover_picks_inner(&mut conn, "").unwrap();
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
        let picks2 = get_discover_picks_inner(&mut conn, "").unwrap();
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
        let picks = get_discover_picks_inner(&mut conn, "").unwrap();
        assert!(picks.is_empty());
    }

    /// Bulk-seed `n` albums (one artist, one genre/year) so query plans are
    /// measured against a table the planner won't dismiss as trivial.
    fn seed_bulk(conn: &rusqlite::Connection, n: usize, genre: &str, year: i64) {
        conn.execute(
            "INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-bulk', 'Bulk')",
            [],
        )
        .unwrap();
        for i in 0..n {
            conn.execute(
                "INSERT INTO albums (id, name, artist, artist_id, year, genre, created)
                 VALUES (?1, ?2, 'Bulk', 'ar-bulk', ?3, ?4, ?5)",
                rusqlite::params![
                    format!("bulk-{i:04}"),
                    format!("Bulk Album {i}"),
                    year,
                    genre,
                    format!("2024-{:02}-{:02}", (i % 12) + 1, (i % 28) + 1)
                ],
            )
            .unwrap();
        }
    }

    /// EXPLAIN QUERY PLAN detail column, newline-joined for assertion output.
    fn explain(conn: &rusqlite::Connection, sql: &str, params: &[&dyn rusqlite::ToSql]) -> String {
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let rows: Vec<String> = stmt
            .query_map(params, |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        rows.join(" | ")
    }

    /// P0-9/P1-3: the genre page must be index-driven and bounded — never a
    /// full scan of `albums`. Ticket 12: the plan must seek the
    /// `(server_id, genre, created)` composite, not just walk the
    /// server partition filtering genre in place.
    #[test]
    fn genre_query_plan_uses_index_not_scan() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, 120, "Alt Rock", 1997);
        let plan = explain(
            &conn,
            ALBUMS_BY_GENRE_SQL,
            &[&"", &"Alt Rock", &1i64, &0i64],
        );
        eprintln!("AFTER[genre]: {plan}");
        assert!(
            !plan.contains("SCAN albums"),
            "genre query full-scans: {plan}"
        );
        assert!(
            plan.contains("idx_albums_server_genre_created"),
            "genre query not index-driven: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "genre query still temp-sorts: {plan}"
        );

        // The keyset (cursor) variant must seek the same composite — no scan,
        // no temp b-tree — with the cursor predicate applied on top.
        let cursor_plan = explain(
            &conn,
            &partition_cursor_sql("genre"),
            &[
                &"",
                &"Alt Rock",
                &Some("2024-01-01".to_string()),
                &0i64,
                &2i64,
            ],
        );
        eprintln!("AFTER[genre-cursor]: {cursor_plan}");
        assert!(
            !cursor_plan.contains("SCAN albums"),
            "genre cursor query full-scans: {cursor_plan}"
        );
        assert!(
            cursor_plan.contains("idx_albums_server_genre_created"),
            "genre cursor query not index-driven: {cursor_plan}"
        );
        assert!(
            !cursor_plan.contains("TEMP B-TREE"),
            "genre cursor query still temp-sorts: {cursor_plan}"
        );
    }

    /// P0-9/P1-3: same guarantee for the year page, on
    /// `(server_id, year, created)`.
    #[test]
    fn year_query_plan_uses_index_not_scan() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, 120, "Rock", 1997);
        let plan = explain(&conn, ALBUMS_BY_YEAR_SQL, &[&"", &1997i64, &1i64, &0i64]);
        eprintln!("AFTER[year]: {plan}");
        assert!(
            !plan.contains("SCAN albums"),
            "year query full-scans: {plan}"
        );
        assert!(
            plan.contains("idx_albums_server_year_created"),
            "year query not index-driven: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "year query still temp-sorts: {plan}"
        );

        let cursor_plan = explain(
            &conn,
            &partition_cursor_sql("year"),
            &[&"", &1997i64, &Some("2024-01-01".to_string()), &0i64, &2i64],
        );
        eprintln!("AFTER[year-cursor]: {cursor_plan}");
        assert!(
            !cursor_plan.contains("SCAN albums"),
            "year cursor query full-scans: {cursor_plan}"
        );
        assert!(
            cursor_plan.contains("idx_albums_server_year_created"),
            "year cursor query not index-driven: {cursor_plan}"
        );
        assert!(
            !cursor_plan.contains("TEMP B-TREE"),
            "year cursor query still temp-sorts: {cursor_plan}"
        );
    }

    /// Recently-added ordering (`ORDER BY created DESC`) must ride the new
    /// composite index instead of a temp b-tree sort over the whole partition.
    #[test]
    fn recently_added_query_plan_uses_created_index() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, 120, "Rock", 1997);
        let sql =
            format!("SELECT {ALBUM_COLS} FROM albums WHERE server_id = ?1 ORDER BY created DESC");
        let plan = explain(&conn, &sql, &[&""]);
        eprintln!("AFTER[recently-added]: {plan}");
        assert!(
            !plan.contains("SCAN albums"),
            "recently-added full-scans: {plan}"
        );
        assert!(
            plan.contains("idx_albums_server_created"),
            "recently-added misses idx_albums_server_created: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "recently-added still sorts: {plan}"
        );
    }

    /// Per-artist album lists filter on `(server_id, artist_id)`; the index
    /// covers the `ORDER BY year` too.
    #[test]
    fn artist_albums_query_plan_uses_artist_index() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, 120, "Rock", 1997);
        let sql = artist_albums_sql(ARTIST_ALBUMS_DEFAULT_ORDER);
        let plan = explain(&conn, &sql, &[&"", &"ar-bulk"]);
        eprintln!("AFTER[artist-albums]: {plan}");
        assert!(
            !plan.contains("SCAN albums"),
            "artist albums full-scan: {plan}"
        );
        assert!(
            plan.contains("idx_albums_server_artist"),
            "artist albums miss idx_albums_server_artist: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "artist albums still sort: {plan}"
        );
    }

    // --- P0-9: bounded genre/year browsing ---------------------------------

    #[test]
    fn get_albums_by_genre_default_page_is_capped_with_next_page_signal() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, (ALBUM_PAGE_DEFAULT + 1) as usize, "Rock", 2001);

        // No limit/offset: bounded by ALBUM_PAGE_DEFAULT, never the full set.
        let page1 = get_albums_by_genre_inner(&conn, "", "Rock", None, None, None).unwrap();
        assert_eq!(page1.albums.len(), ALBUM_PAGE_DEFAULT as usize);
        assert!(page1.has_more, "a full page must signal the next one");

        // Second page drains the remainder exactly.
        let page2 =
            get_albums_by_genre_inner(&conn, "", "Rock", None, Some(ALBUM_PAGE_DEFAULT), None)
                .unwrap();
        assert_eq!(page2.albums.len(), 1);
        assert!(!page2.has_more);
    }

    #[test]
    fn get_albums_by_year_default_page_is_capped_with_next_page_signal() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, (ALBUM_PAGE_DEFAULT + 1) as usize, "Rock", 2001);

        let page1 = get_albums_by_year_inner(&conn, "", 2001, None, None, None).unwrap();
        assert_eq!(page1.albums.len(), ALBUM_PAGE_DEFAULT as usize);
        assert!(page1.has_more);

        let page2 = get_albums_by_year_inner(&conn, "", 2001, None, Some(ALBUM_PAGE_DEFAULT), None)
            .unwrap();
        assert_eq!(page2.albums.len(), 1);
        assert!(!page2.has_more);
    }

    #[test]
    fn album_page_limit_is_clamped_to_max() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, (ALBUM_PAGE_MAX + 1) as usize, "Rock", 2001);

        // Absurd limit — clamped to ALBUM_PAGE_MAX, still not the whole table.
        let page =
            get_albums_by_genre_inner(&conn, "", "Rock", Some(u64::MAX), Some(0), None).unwrap();
        assert_eq!(page.albums.len(), ALBUM_PAGE_MAX as usize);
        assert!(page.has_more);

        // Past-the-end offset: empty page, no next-page signal.
        let past =
            get_albums_by_genre_inner(&conn, "", "Rock", None, Some(u64::MAX), None).unwrap();
        assert!(past.albums.is_empty());
        assert!(!past.has_more);
    }

    #[test]
    fn genre_pages_are_ordered_and_disjoint() {
        let conn = db::in_memory_db();
        seed(&conn);
        let page1 =
            get_albums_by_genre_inner(&conn, "", "Alt Rock", Some(1), Some(0), None).unwrap();
        let page2 =
            get_albums_by_genre_inner(&conn, "", "Alt Rock", Some(1), Some(1), None).unwrap();
        assert_eq!(page1.albums.len(), 1);
        assert_eq!(page2.albums.len(), 1);
        assert_ne!(page1.albums[0].id, page2.albums[0].id);
        assert!(page1.has_more, "a middle page must still signal more");
        // created DESC: al-2 (2024-01-02) precedes al-1 (2024-01-01).
        assert_eq!(page1.albums[0].id, "al-2");
        assert_eq!(page2.albums[0].id, "al-1");
        assert!(!page2.has_more);
    }

    /// Tie-heavy partition: three-way and two-way `created` ties, a gap, the
    /// newest row, and a `created IS NULL` tail — every shape the keyset
    /// predicate has to order. All rows share genre Rock / year 2001 so the
    /// same fixture drives both partitions.
    fn seed_keyset_fixture(conn: &rusqlite::Connection) {
        conn.execute(
            "INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-ks', 'KS')",
            [],
        )
        .unwrap();
        let rows: [(&str, Option<&str>); 10] = [
            ("ks-1", Some("2024-01-05")),
            ("ks-2", Some("2024-01-05")),
            ("ks-3", Some("2024-01-05")),
            ("ks-4", Some("2024-03-01")),
            ("ks-5", Some("2024-03-01")),
            ("ks-6", Some("2024-06-15")),
            ("ks-7", Some("2024-12-31")),
            ("ks-8", None),
            ("ks-9", None),
            ("ks-10", None),
        ];
        for (id, created) in rows {
            conn.execute(
                "INSERT INTO albums (id, name, artist, artist_id, year, genre, created)
                 VALUES (?1, ?2, 'KS', 'ar-ks', 2001, 'Rock', ?3)",
                rusqlite::params![id, format!("Album {id}"), created],
            )
            .unwrap();
        }
    }

    /// Ground truth: `created DESC, rowid DESC` — ties broken by descending
    /// rowid (insertion order reversed), NULL `created` last.
    const KEYSET_EXPECTED: [&str; 10] = [
        "ks-7", "ks-6", "ks-5", "ks-4", "ks-3", "ks-2", "ks-1", "ks-10", "ks-9", "ks-8",
    ];

    /// Walk genre pages purely via `next_cursor`, collecting ids in visit
    /// order. Returns (page count, visited ids).
    fn walk_genre_keyset(conn: &rusqlite::Connection, page_size: u64) -> (usize, Vec<String>) {
        let mut visited = Vec::new();
        let mut cursor: Option<String> = None;
        let mut pages = 0;
        loop {
            let page = get_albums_by_genre_inner(
                conn,
                "",
                "Rock",
                Some(page_size),
                None,
                cursor.as_deref(),
            )
            .unwrap();
            pages += 1;
            assert!(
                page.albums.len() as u64 <= page_size,
                "page exceeded its own limit"
            );
            visited.extend(page.albums.iter().map(|a| a.id.clone()));
            match page.next_cursor {
                Some(next) => {
                    assert!(page.has_more, "next_cursor must pair with has_more");
                    cursor = Some(next);
                }
                None => {
                    assert!(!page.has_more, "has_more without a next_cursor");
                    break;
                }
            }
            assert!(pages <= 20, "keyset walk failed to terminate");
        }
        (pages, visited)
    }

    /// Ticket 12: walking genre pages by cursor must visit every row exactly
    /// once, in the same deterministic order as one unpaginated read — no
    /// dupes or skips across `created` ties or the NULL-created tail, for
    /// page sizes that split ties apart.
    #[test]
    fn genre_keyset_walk_covers_every_row_once() {
        let conn = db::in_memory_db();
        seed_keyset_fixture(&conn);

        // Full offset-mode read pins the order (ties + NULL tail).
        let full =
            get_albums_by_genre_inner(&conn, "", "Rock", Some(u64::MAX), Some(0), None).unwrap();
        assert!(!full.has_more, "fixture must fit one clamped page");
        let expected: Vec<String> = full.albums.iter().map(|a| a.id.clone()).collect();
        assert_eq!(expected, KEYSET_EXPECTED, "offset order drifted");

        for page_size in [3u64, 4u64] {
            let (pages, walked) = walk_genre_keyset(&conn, page_size);
            assert_eq!(
                walked, expected,
                "keyset walk diverged from ground truth at page_size={page_size}"
            );
            assert!(pages >= 3, "fixture too small to stress boundaries");
            let mut dedup = walked.clone();
            dedup.sort();
            dedup.dedup();
            assert_eq!(
                dedup.len(),
                walked.len(),
                "duplicate row at page_size={page_size}"
            );
        }
    }

    /// Same guarantee for the year partition (shared fixture, shared order).
    #[test]
    fn year_keyset_walk_covers_every_row_once() {
        let conn = db::in_memory_db();
        seed_keyset_fixture(&conn);

        let full =
            get_albums_by_year_inner(&conn, "", 2001, Some(u64::MAX), Some(0), None).unwrap();
        let expected: Vec<String> = full.albums.iter().map(|a| a.id.clone()).collect();
        assert_eq!(expected, KEYSET_EXPECTED);

        let mut visited = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let page = get_albums_by_year_inner(&conn, "", 2001, Some(3), None, cursor.as_deref())
                .unwrap();
            visited.extend(page.albums.iter().map(|a| a.id.clone()));
            match page.next_cursor {
                Some(next) => {
                    assert!(page.has_more);
                    cursor = Some(next);
                }
                None => {
                    assert!(!page.has_more);
                    break;
                }
            }
            assert!(visited.len() < 40, "year keyset walk failed to terminate");
        }
        assert_eq!(visited, expected, "year keyset walk diverged");
    }

    /// A cursor is an opaque contract — malformed tokens must fail loudly
    /// (Database error), never silently re-serve page one.
    #[test]
    fn keyset_rejects_garbage_cursor() {
        let conn = db::in_memory_db();
        seed_keyset_fixture(&conn);
        for bad in ["not-json", "[1,2,3]", "\"x\"", "[]"] {
            assert!(
                get_albums_by_genre_inner(&conn, "", "Rock", None, None, Some(bad)).is_err(),
                "garbage cursor accepted: {bad}"
            );
        }
        assert!(
            get_albums_by_year_inner(&conn, "", 2001, None, None, Some("nope")).is_err(),
            "garbage cursor accepted for year"
        );
    }

    /// Ticket 12: `get_all_albums(None, None)` must stay bounded — default
    /// LIST_PAGE_DEFAULT, hard cap LIST_PAGE_MAX — instead of streaming the
    /// whole library over the command boundary.
    #[test]
    fn get_all_albums_default_limit_is_bounded() {
        let conn = db::in_memory_db();
        let total = crate::queries::LIST_PAGE_MAX as usize + 1; // 501
        seed_bulk(&conn, total, "Rock", 2001);

        let default_page = get_all_albums_inner(&conn, "", None, None, None, None).unwrap();
        assert_eq!(
            default_page.len(),
            crate::queries::LIST_PAGE_DEFAULT as usize
        );

        let capped = get_all_albums_inner(&conn, "", Some(u64::MAX), Some(0), None, None).unwrap();
        assert_eq!(capped.len(), crate::queries::LIST_PAGE_MAX as usize);
        assert!(
            capped.len() < total,
            "cap must actually cut the library off"
        );

        // Offset paging still walks the rest without overlap.
        let second = get_all_albums_inner(
            &conn,
            "",
            None,
            Some(crate::queries::LIST_PAGE_DEFAULT),
            None,
            None,
        )
        .unwrap();
        assert_eq!(second.len(), crate::queries::LIST_PAGE_DEFAULT as usize);
        assert_ne!(default_page[0].id, second[0].id);
    }

    // --- Ticket 31: SQL-backed sort params --------------------------------

    /// Explicit `sort_by`/`sort_dir` change the row order the SQL returns —
    /// no client-side re-sort needed.
    #[test]
    fn sort_params_reorder_album_page() {
        let conn = db::in_memory_db();
        seed(&conn);

        let ids = |sort_by: &str, sort_dir: &str| -> Vec<String> {
            get_all_albums_inner(&conn, "", None, None, Some(sort_by), Some(sort_dir))
                .unwrap()
                .into_iter()
                .map(|a| a.name)
                .collect()
        };
        assert_eq!(ids("title", "asc"), ["Homogenic", "Kid A", "OK Computer"]);
        // year DESC, created DESC: 2000 first, then the 1997 tie newest-first.
        assert_eq!(ids("year", "desc"), ["Kid A", "Homogenic", "OK Computer"]);
        assert_eq!(ids("year", "asc"), ["OK Computer", "Homogenic", "Kid A"]);
        // genre ASC groups Alt Rock, then Electronic (ties keep created ASC).
        assert_eq!(ids("genre", "asc"), ["OK Computer", "Kid A", "Homogenic"]);
    }

    /// Omitting sort params must equal asking for the documented default
    /// (`added desc`) — the two code paths cannot drift apart.
    #[test]
    fn default_order_equals_explicit_added_desc() {
        let conn = db::in_memory_db();
        seed(&conn);
        let default = get_all_albums_inner(&conn, "", None, None, None, None).unwrap();
        let explicit =
            get_all_albums_inner(&conn, "", None, None, Some("added"), Some("desc")).unwrap();
        fn names(rows: &[AlbumRow]) -> Vec<&str> {
            rows.iter().map(|r| r.name.as_str()).collect()
        }
        assert_eq!(names(&default), names(&explicit));
        assert_eq!(default.len(), 3);
    }

    /// Per-artist lists honour the same allowlist, with their own `year`
    /// tie-break (see `ARTIST_ALBUM_KEYS`).
    #[test]
    fn artist_albums_honour_sort_params() {
        let conn = db::in_memory_db();
        seed(&conn);
        let names = |sort_by: Option<&str>, sort_dir: Option<&str>| -> Vec<String> {
            get_albums_by_artist_inner(&conn, "", "ar-1", sort_by, sort_dir)
                .unwrap()
                .into_iter()
                .map(|a| a.name)
                .collect()
        };
        assert_eq!(names(None, None), ["Kid A", "Homogenic", "OK Computer"]);
        assert_eq!(
            names(Some("title"), Some("asc")),
            ["Homogenic", "Kid A", "OK Computer"]
        );
        assert_eq!(
            names(Some("title"), Some("desc")),
            ["OK Computer", "Kid A", "Homogenic"]
        );
    }

    /// An unknown key or direction is an error, not a silent fallback to the
    /// default order.
    #[test]
    fn unknown_sort_params_are_rejected() {
        let conn = db::in_memory_db();
        seed(&conn);
        for (by, dir) in [
            (Some("nonsense"), None),
            (Some("title"), Some("up")),
            (Some(""), Some("asc")),
        ] {
            assert!(
                get_all_albums_inner(&conn, "", None, None, by, dir).is_err(),
                "accepted sort_by={by:?} sort_dir={dir:?}"
            );
        }
        assert!(get_albums_by_artist_inner(&conn, "", "ar-1", Some("title"), Some("up")).is_err());
    }

    /// Ticket 31: the sorted statements stay index-driven — `created DESC,
    /// rowid DESC` and `year, created, rowid DESC` must not fall back to a
    /// scan + temp b-tree just because a sort param was supplied.
    #[test]
    fn sorted_album_page_plans_stay_on_ticket_12_indexes() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, 120, "Rock", 1997);

        let added = explain(
            &conn,
            &albums_page_sql("created DESC, rowid DESC"),
            &[&"", &100i64, &0i64],
        );
        eprintln!("AFTER[sorted-added]: {added}");
        assert!(
            !added.contains("SCAN albums"),
            "sorted page full-scans: {added}"
        );
        assert!(
            added.contains("idx_albums_server_created"),
            "sorted page misses created index: {added}"
        );
        assert!(
            !added.contains("TEMP B-TREE"),
            "sorted page temp-sorts: {added}"
        );

        let year = explain(
            &conn,
            &albums_page_sql("year DESC, created DESC, rowid DESC"),
            &[&"", &100i64, &0i64],
        );
        eprintln!("AFTER[sorted-year]: {year}");
        assert!(
            !year.contains("SCAN albums"),
            "year sort full-scans: {year}"
        );
        assert!(
            year.contains("idx_albums_server_year_created"),
            "year sort misses year index: {year}"
        );
        assert!(
            !year.contains("TEMP B-TREE"),
            "year sort temp-sorts: {year}"
        );

        let genre = explain(
            &conn,
            &albums_page_sql("genre ASC, created ASC, rowid ASC"),
            &[&"", &100i64, &0i64],
        );
        eprintln!("AFTER[sorted-genre]: {genre}");
        assert!(
            genre.contains("idx_albums_server_genre_created"),
            "genre sort misses genre index: {genre}"
        );
        assert!(
            !genre.contains("TEMP B-TREE"),
            "genre sort temp-sorts: {genre}"
        );
    }

    /// The per-artist page's `year, rowid` tie-break rides
    /// `idx_albums_server_artist (server_id, artist_id, year)` — no temp
    /// b-tree, same guarantee as the default order.
    #[test]
    fn sorted_artist_albums_plan_uses_artist_index() {
        let conn = db::in_memory_db();
        seed_bulk(&conn, 120, "Rock", 1997);
        let sql = artist_albums_sql("year DESC, rowid DESC");
        let plan = explain(&conn, &sql, &[&"", &"ar-bulk"]);
        eprintln!("AFTER[artist-albums-sorted]: {plan}");
        assert!(
            !plan.contains("SCAN albums"),
            "sorted artist albums full-scan: {plan}"
        );
        assert!(
            plan.contains("idx_albums_server_artist"),
            "sorted artist albums miss artist index: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "sorted artist albums still sort: {plan}"
        );
    }
}
