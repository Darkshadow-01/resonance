use super::sort::{order_by, PLAYLIST_KEYS};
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
    /// Ticket 36: server-declared smart playlist (OpenSubsonic
    /// `readonly` + `validUntil`). Always `false` on servers without the
    /// extension — the client never evaluates rules locally.
    pub smart: bool,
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
        smart: row.get::<_, i64>(8)? != 0,
    })
}

/// Default playlist order: case-insensitive name (matches the frontend's
/// `PLAYLIST_SORT_DEFAULT`, `name asc`). Rides
/// `idx_playlists_server_name_nocase`.
pub(crate) const PLAYLISTS_DEFAULT_ORDER: &str = "name COLLATE NOCASE";

/// List SQL for one server's playlists. `order` is an allowlisted body from
/// [`order_by`] (or [`PLAYLISTS_DEFAULT_ORDER`]) — never caller text.
pub(crate) fn playlists_page_sql(order: &str) -> String {
    format!(
        "SELECT id, name, comment, owner, song_count, duration, created, cover_art, smart
         FROM playlists WHERE server_id = ?1 ORDER BY {order} LIMIT ?2"
    )
}

/// Bounded: this command takes no paging args over IPC, so the row cap *is*
/// the cap (`LIST_PAGE_MAX`) — a playlist list can never ship the whole table.
///
/// `sort_by` / `sort_dir` are allowlisted server-side (ticket 31).
#[tauri::command]
pub async fn get_playlists(
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: State<'_, DbState>,
) -> AppResult<Vec<PlaylistRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_playlists_inner(&conn, &sid, sort_by.as_deref(), sort_dir.as_deref())
}

pub(crate) fn get_playlists_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    sort_by: Option<&str>,
    sort_dir: Option<&str>,
) -> AppResult<Vec<PlaylistRow>> {
    let order = order_by(PLAYLIST_KEYS, sort_by, sort_dir)?
        .unwrap_or_else(|| PLAYLISTS_DEFAULT_ORDER.into());
    let sql = playlists_page_sql(&order);
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(
            rusqlite::params![server_id, crate::queries::LIST_PAGE_MAX as i64],
            map_playlist,
        )?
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
            .prepare("SELECT id, name, comment, owner, song_count, duration, created, cover_art, smart FROM playlists WHERE id = 'pl-1'")
            .unwrap();
        let row = stmt.query_row([], map_playlist).unwrap();
        assert_eq!(row.id, "pl-1");
        assert_eq!(row.name, "Favorites");
        assert_eq!(row.comment, Some("My songs".into()));
        assert_eq!(row.song_count, Some(25));
        assert!(!row.smart);
    }

    /// Ticket 36: `smart` reads back as `true` for a flagged row.
    #[test]
    fn map_playlist_reads_smart_flag() {
        let conn = db::in_memory_db();
        conn.execute(
            "INSERT INTO playlists (id, name, smart) VALUES ('pl-9', 'Smart Mix', 1)",
            [],
        )
        .unwrap();
        let mut stmt = conn
            .prepare("SELECT id, name, comment, owner, song_count, duration, created, cover_art, smart FROM playlists WHERE id = 'pl-9'")
            .unwrap();
        let row = stmt.query_row([], map_playlist).unwrap();
        assert!(row.smart);
        assert_eq!(row.name, "Smart Mix");
    }

    /// Ticket 12: playlist ordering rides the NOCASE composite, not a sort.
    #[test]
    fn playlist_list_sorted_plan_uses_nocase_index() {
        let conn = db::in_memory_db();
        for i in 0..150 {
            conn.execute(
                "INSERT INTO playlists (id, name) VALUES (?1, ?2)",
                rusqlite::params![format!("pl-{i:04}"), format!("Playlist {i:04}")],
            )
            .unwrap();
        }
        let mut stmt = conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN {}",
                playlists_page_sql(PLAYLISTS_DEFAULT_ORDER)
            ))
            .unwrap();
        let plan: String = stmt
            .query_map(rusqlite::params!["", 10i64], |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("AFTER[playlists-nocase]: {plan}");
        assert!(
            plan.contains("idx_playlists_server_name_nocase"),
            "playlist sort misses idx_playlists_server_name_nocase: {plan}"
        );
        assert!(
            !plan.contains("SCAN playlists"),
            "playlist list full-scans: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "playlist list still temp-sorts: {plan}"
        );
    }

    /// The no-arg command stays bounded: seeding past the cap must not
    /// return everything.
    #[test]
    fn get_playlists_is_bounded() {
        let conn = db::in_memory_db();
        for i in 0..(crate::queries::LIST_PAGE_MAX + 10) {
            conn.execute(
                "INSERT INTO playlists (id, name) VALUES (?1, ?2)",
                rusqlite::params![format!("pl-{i}"), format!("Playlist {i}")],
            )
            .unwrap();
        }
        let rows = get_playlists_inner(&conn, "", None, None).unwrap();
        assert_eq!(rows.len(), crate::queries::LIST_PAGE_MAX as usize);
    }

    // --- Ticket 31: SQL-backed sort params --------------------------------

    fn seed_playlists(conn: &rusqlite::Connection) {
        conn.execute_batch(
            "INSERT INTO playlists (id, name, song_count, created) VALUES ('pl-1', 'Workout', 12, '2024-03-01');
             INSERT INTO playlists (id, name, song_count, created) VALUES ('pl-2', 'chill mix', 40, '2024-01-15');
             INSERT INTO playlists (id, name, song_count, created) VALUES ('pl-3', 'Alpha', 7, '2024-02-10');",
        ).unwrap();
    }

    /// Explicit sort params reorder the playlist list.
    #[test]
    fn sort_params_reorder_playlists() {
        let conn = db::in_memory_db();
        seed_playlists(&conn);
        let names = |sort_by: &str, sort_dir: &str| -> Vec<String> {
            get_playlists_inner(&conn, "", Some(sort_by), Some(sort_dir))
                .unwrap()
                .into_iter()
                .map(|p| p.name)
                .collect()
        };
        assert_eq!(names("name", "asc"), ["Alpha", "chill mix", "Workout"]);
        assert_eq!(names("name", "desc"), ["Workout", "chill mix", "Alpha"]);
        assert_eq!(names("created", "asc"), ["chill mix", "Alpha", "Workout"]);
        assert_eq!(names("tracks", "desc"), ["chill mix", "Workout", "Alpha"]);
    }

    /// No params → the documented default (`name asc`).
    #[test]
    fn default_order_equals_explicit_name_asc() {
        let conn = db::in_memory_db();
        seed_playlists(&conn);
        let default = get_playlists_inner(&conn, "", None, None).unwrap();
        let explicit = get_playlists_inner(&conn, "", Some("name"), Some("asc")).unwrap();
        assert_eq!(default.len(), 3);
        for (a, b) in default.iter().zip(&explicit) {
            assert_eq!(a.id, b.id);
        }
    }

    /// Unknown keys/directions are rejected, never interpolated.
    #[test]
    fn unknown_sort_params_are_rejected() {
        let conn = db::in_memory_db();
        seed_playlists(&conn);
        for (by, dir) in [
            (Some("owner"), None),
            (Some("name"), Some("ASC; DROP TABLE playlists")),
            (Some("name DESC, (SELECT 1)"), None),
        ] {
            assert!(
                get_playlists_inner(&conn, "", by, dir).is_err(),
                "accepted sort_by={by:?} sort_dir={dir:?}"
            );
        }
        // The table is still there.
        conn.prepare("SELECT id FROM playlists").unwrap();
    }

    /// The explicitly sorted statement stays on the NOCASE composite.
    #[test]
    fn sorted_playlist_plan_stays_on_nocase_index() {
        let conn = db::in_memory_db();
        for i in 0..150 {
            conn.execute(
                "INSERT INTO playlists (id, name) VALUES (?1, ?2)",
                rusqlite::params![format!("pl-{i:04}"), format!("Playlist {i:04}")],
            )
            .unwrap();
        }
        let mut stmt = conn
            .prepare(&format!(
                "EXPLAIN QUERY PLAN {}",
                playlists_page_sql("name COLLATE NOCASE DESC, rowid DESC")
            ))
            .unwrap();
        let plan: String = stmt
            .query_map(rusqlite::params!["", 10i64], |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("AFTER[playlists-sorted-desc]: {plan}");
        assert!(
            plan.contains("idx_playlists_server_name_nocase"),
            "sorted playlists miss NOCASE index: {plan}"
        );
        assert!(
            !plan.contains("SCAN playlists"),
            "sorted playlists full-scan: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "sorted playlists temp-sorts: {plan}"
        );
    }
}
