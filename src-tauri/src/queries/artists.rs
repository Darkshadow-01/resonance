use super::sort::{order_by, ARTIST_KEYS};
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

/// Default artist order: case-insensitive name (matches the frontend's
/// `ARTIST_SORT_DEFAULT`, `name asc`). Rides `idx_artists_server_name_nocase`.
pub(crate) const ARTISTS_DEFAULT_ORDER: &str = "name COLLATE NOCASE";

/// Page SQL for one server's artist list. `order` is an allowlisted body
/// from [`order_by`] (or [`ARTISTS_DEFAULT_ORDER`]) — never caller text.
pub(crate) fn artists_page_sql(order: &str) -> String {
    format!(
        "SELECT id, name, album_count, cover_art, starred FROM artists WHERE server_id = ?1
         ORDER BY {order} LIMIT ?2 OFFSET ?3"
    )
}

/// Paginated artist list. `limit=None` falls back to the bounded default page;
/// an omitted pair can never mean "unbounded".
///
/// `sort_by` / `sort_dir` are allowlisted server-side (ticket 31).
#[tauri::command]
pub async fn get_all_artists(
    limit: Option<u64>,
    offset: Option<u64>,
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<ArtistRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_all_artists_inner(
        &conn,
        &sid,
        limit,
        offset,
        sort_by.as_deref(),
        sort_dir.as_deref(),
    )
}

pub(crate) fn get_all_artists_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    limit: Option<u64>,
    offset: Option<u64>,
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
) -> AppResult<Vec<ArtistRow>> {
    // Always bounded: `limit=None` means "default page", never "whole table".
    let limit = limit
        .unwrap_or(super::LIST_PAGE_DEFAULT)
        .clamp(1, super::LIST_PAGE_MAX) as i64;
    let offset = offset.unwrap_or(0).min(i64::MAX as u64) as i64;
    let order =
        order_by(ARTIST_KEYS, sort_by, sort_dir)?.unwrap_or_else(|| ARTISTS_DEFAULT_ORDER.into());
    let sql = artists_page_sql(&order);
    let mut stmt = conn.prepare(&sql)?;
    let mut cursor = stmt.query(rusqlite::params![server_id, limit, offset])?;
    let mut rows = Vec::new();
    while let Some(row) = cursor.next()? {
        rows.push(map_artist(row)?);
    }
    Ok(rows)
}

#[tauri::command]
pub async fn get_artist(
    artist_id: String,
    db_state: State<'_, DbState>,
) -> AppResult<Option<ArtistRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    let mut stmt = conn.prepare(
        "SELECT id, name, album_count, cover_art, starred FROM artists WHERE server_id = ?1 AND id = ?2",
    )?;
    let mut rows = stmt.query_map(rusqlite::params![sid, artist_id], map_artist)?;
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
        let rows = get_all_artists_inner(&conn, "", None, None, None, None).unwrap();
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
        let page1 = get_all_artists_inner(&conn, "", Some(2), Some(0), None, None).unwrap();
        assert_eq!(page1.len(), 2);
        assert_eq!(page1[0].name, "Aphex Twin");
        assert_eq!(page1[1].name, "Björk");
        let page2 = get_all_artists_inner(&conn, "", Some(2), Some(2), None, None).unwrap();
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
        let rows = get_all_artists_inner(&conn, "", None, Some(2), None, None).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "Radiohead");
    }

    /// Ticket 12: `ORDER BY name COLLATE NOCASE` must ride the NOCASE
    /// composite, not sort the table in a temp b-tree.
    #[test]
    fn artist_list_sorted_plan_uses_nocase_index() {
        let conn = db::in_memory_db();
        for i in 0..150 {
            conn.execute(
                "INSERT INTO artists (id, name) VALUES (?1, ?2)",
                rusqlite::params![format!("ar-{i:04}"), format!("Artist {i:04}")],
            )
            .unwrap();
        }
        let mut stmt = conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN {}",
                artists_page_sql(ARTISTS_DEFAULT_ORDER)
            ))
            .unwrap();
        let plan: String = stmt
            .query_map(rusqlite::params!["", 10i64, 0i64], |r| {
                r.get::<_, String>(3)
            })
            .unwrap()
            .map(|r| r.unwrap())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("AFTER[artists-nocase]: {plan}");
        assert!(
            plan.contains("idx_artists_server_name_nocase"),
            "artist sort misses idx_artists_server_name_nocase: {plan}"
        );
        assert!(
            !plan.contains("SCAN artists"),
            "artist list full-scans: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "artist list still temp-sorts: {plan}"
        );
    }

    // --- Ticket 31: SQL-backed sort params --------------------------------

    /// Explicit sort params change the SQL's row order.
    #[test]
    fn sort_params_reorder_artist_page() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-1', 'Radiohead', 9);
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-2', 'Bjork', 5);
             INSERT OR IGNORE INTO artists (id, name, album_count) VALUES ('ar-3', 'Aphex Twin', 12);",
        ).unwrap();
        let names = |sort_by: &str, sort_dir: &str| -> Vec<String> {
            get_all_artists_inner(&conn, "", None, None, Some(sort_by), Some(sort_dir))
                .unwrap()
                .into_iter()
                .map(|a| a.name)
                .collect()
        };
        assert_eq!(names("name", "asc"), ["Aphex Twin", "Bjork", "Radiohead"]);
        assert_eq!(names("name", "desc"), ["Radiohead", "Bjork", "Aphex Twin"]);
        // Biggest album library first, explicit direction beats the default.
        assert_eq!(names("albums", "asc"), ["Bjork", "Radiohead", "Aphex Twin"]);
        assert_eq!(
            names("albums", "desc"),
            ["Aphex Twin", "Radiohead", "Bjork"]
        );
    }

    /// No params → the documented default (`name asc`), identical to asking
    /// for it explicitly.
    #[test]
    fn default_order_equals_explicit_name_asc() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-1', 'Radiohead');
             INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-2', 'Bjork');",
        )
        .unwrap();
        let default = get_all_artists_inner(&conn, "", None, None, None, None).unwrap();
        let explicit =
            get_all_artists_inner(&conn, "", None, None, Some("name"), Some("asc")).unwrap();
        assert_eq!(default.len(), explicit.len());
        for (a, b) in default.iter().zip(&explicit) {
            assert_eq!(a.id, b.id);
        }
    }

    /// Unknown keys/directions error out instead of silently re-sorting.
    #[test]
    fn unknown_sort_params_are_rejected() {
        let conn = db::in_memory_db();
        for (by, dir) in [
            (Some("album_count"), None),
            (Some("name"), Some("sideways")),
            (Some("name; DROP TABLE artists"), None),
        ] {
            assert!(
                get_all_artists_inner(&conn, "", None, None, by, dir).is_err(),
                "accepted sort_by={by:?} sort_dir={dir:?}"
            );
        }
        let still_there: i64 = conn
            .query_row("SELECT COUNT(*) FROM artists", [], |r| r.get(0))
            .unwrap();
        let _ = still_there;
    }

    /// The explicitly sorted statement stays on the NOCASE composite — a
    /// sort param must not degrade the plan the default order enjoys.
    #[test]
    fn sorted_artist_plan_stays_on_nocase_index() {
        let conn = db::in_memory_db();
        for i in 0..150 {
            conn.execute(
                "INSERT INTO artists (id, name) VALUES (?1, ?2)",
                rusqlite::params![format!("ar-{i:04}"), format!("Artist {i:04}")],
            )
            .unwrap();
        }
        let mut stmt = conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN {}",
                artists_page_sql("name COLLATE NOCASE DESC, rowid DESC")
            ))
            .unwrap();
        let plan: String = stmt
            .query_map(rusqlite::params!["", 10i64, 0i64], |r| {
                r.get::<_, String>(3)
            })
            .unwrap()
            .map(|r| r.unwrap())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("AFTER[artists-sorted-desc]: {plan}");
        assert!(
            plan.contains("idx_artists_server_name_nocase"),
            "sorted artists miss NOCASE index: {plan}"
        );
        assert!(
            !plan.contains("SCAN artists"),
            "sorted artists full-scan: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "sorted artists temp-sorts: {plan}"
        );
    }
}
