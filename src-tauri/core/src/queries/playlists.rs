use super::sort::{order_by, PLAYLIST_KEYS};
use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Row;
use serde::Serialize;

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
pub async fn get_playlists(
    sort_by: Option<String>,
    sort_dir: Option<String>,
    db_state: &DbState,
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

/// Search synced playlists locally by case-insensitive substring on `name` or
/// `comment` within the active server partition (Spotlight search).
pub async fn search_playlists_local(
    query: String,
    limit: Option<u64>,
    db_state: &DbState,
) -> AppResult<Vec<PlaylistRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    search_playlists_local_inner(&conn, &sid, &query, limit)
}

pub(crate) fn search_playlists_local_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    query: &str,
    limit: Option<u64>,
) -> AppResult<Vec<PlaylistRow>> {
    let trimmed = query.trim().to_lowercase();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    let pattern = format!("%{trimmed}%");
    let limit = limit.unwrap_or(15).clamp(1, 50) as i64;
    let mut stmt = conn.prepare(
        "SELECT id, name, comment, owner, song_count, duration, created, cover_art, smart
         FROM playlists
         WHERE server_id = ?1
           AND (LOWER(name) LIKE ?2 OR LOWER(COALESCE(comment, '')) LIKE ?2)
         ORDER BY CASE WHEN LOWER(name) LIKE ?3 THEN 0 ELSE 1 END ASC,
                  name COLLATE NOCASE ASC
         LIMIT ?4",
    )?;
    let prefix = format!("{trimmed}%");
    let rows = stmt
        .query_map(
            rusqlite::params![server_id, pattern, prefix, limit],
            map_playlist,
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::items_after_test_module
)]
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

    // --- Ticket 09: server-observed snapshot -----------------------------

    #[test]
    fn server_snapshot_round_trips_in_order() {
        let conn = db::in_memory_db();
        let ids = vec!["a".to_string(), "b".to_string()];
        replace_server_snapshot(&conn, "s1", "p1", &ids).unwrap();
        assert_eq!(get_server_snapshot(&conn, "s1", "p1").unwrap(), Some(ids));
    }

    #[test]
    fn replace_server_snapshot_drops_old_rows_and_empty_ids() {
        let conn = db::in_memory_db();
        replace_server_snapshot(&conn, "s1", "p1", &["a".into(), "b".into()]).unwrap();
        replace_server_snapshot(&conn, "s1", "p1", &["c".into(), "".into(), "d".into()]).unwrap();
        assert_eq!(
            get_server_snapshot(&conn, "s1", "p1").unwrap(),
            Some(vec!["c".into(), "d".into()])
        );
    }

    #[test]
    fn get_server_snapshot_is_none_for_unknown_and_cleared() {
        let conn = db::in_memory_db();
        assert_eq!(get_server_snapshot(&conn, "s1", "p1").unwrap(), None);
        replace_server_snapshot(&conn, "s1", "p1", &["a".into()]).unwrap();
        clear_server_snapshot(&conn, "s1", "p1").unwrap();
        assert_eq!(get_server_snapshot(&conn, "s1", "p1").unwrap(), None);
    }
}

/// Replace a playlist's local track snapshot with server entries: upsert any
/// missing track rows (`INSERT OR IGNORE` — existing rows keep their
/// library-synced data, including ratings), rewrite positions in payload
/// order, and refresh the row's `song_count`. Shared by the smart-playlist
/// refresh path and `sync_playlists` so the two writers can never drift on
/// the track column list.
///
/// Position semantics match the historical sync path: positions follow the
/// entry index, so a skipped empty-id entry leaves a gap (fine — `rowid`
/// order still ascends with `position`).
pub fn replace_playlist_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    entries: &[crate::subsonic_client::AlbumSong],
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    {
        let mut stmt = conn.prepare(
            "INSERT OR IGNORE INTO tracks (server_id, id, title, album, artist, track, year, genre,
                  cover_art, size, duration, bit_rate, path, album_id, artist_id, starred,
                  track_gain, album_gain, track_peak, album_peak, rating,
                  bit_depth, sampling_rate, channel_count, suffix)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25)",
        )?;
        for entry in entries {
            if entry.id.is_empty() {
                continue;
            }
            let rg = entry.replay_gain.as_ref();
            stmt.execute(rusqlite::params![
                server_id,
                entry.id,
                entry.title,
                entry.album,
                entry.artist,
                entry.track,
                entry.year,
                entry.genre,
                entry.cover_art,
                entry.size,
                entry.duration,
                entry.bit_rate,
                entry.path,
                entry.album_id,
                entry.artist_id,
                entry.starred,
                rg.as_ref().and_then(|g| g.track_gain),
                rg.as_ref().and_then(|g| g.album_gain),
                rg.as_ref().and_then(|g| g.track_peak),
                rg.as_ref().and_then(|g| g.album_peak),
                entry.user_rating.filter(|&r| r > 0),
                entry.bit_depth,
                entry.sampling_rate,
                entry.channel_count,
                entry.suffix
            ])?;
        }
    }
    {
        let mut stmt = conn.prepare(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position) VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (pos, entry) in entries.iter().enumerate() {
            if entry.id.is_empty() {
                continue;
            }
            stmt.execute(rusqlite::params![
                server_id,
                playlist_id,
                entry.id,
                pos as i64
            ])?;
        }
    }
    refresh_song_count(conn, server_id, playlist_id)?;
    Ok(())
}

/// Replace the persisted server-observed snapshot for one playlist.
///
/// This is the only source of `baseTrackIds` for queued mutations. It is
/// populated from server `getPlaylist` responses and confirmed online
/// mutations — never from `playlist_tracks`, which `apply_local_change`
/// mutates optimistically at enqueue.
///
/// The delete+insert runs in one transaction unless the caller already holds
/// one (`sync_playlists` passes its transaction), so a mid-write failure
/// cannot leave a half snapshot.
pub fn replace_server_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<()> {
    if conn.is_autocommit() {
        let tx = conn.unchecked_transaction()?;
        write_server_snapshot(&tx, server_id, playlist_id, track_ids)?;
        tx.commit()?;
        Ok(())
    } else {
        write_server_snapshot(conn, server_id, playlist_id, track_ids)
    }
}

fn write_server_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_snapshots WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    let mut stmt = conn.prepare(
        "INSERT INTO playlist_snapshots (server_id, playlist_id, position, track_id)
         VALUES (?1, ?2, ?3, ?4)",
    )?;
    for (position, id) in track_ids.iter().filter(|id| !id.is_empty()).enumerate() {
        stmt.execute(rusqlite::params![
            server_id,
            playlist_id,
            position as i64,
            id
        ])?;
    }
    Ok(())
}

/// Ordered ids of the last server-observed snapshot, or `None` when this
/// playlist has never been observed on this server. An empty playlist also
/// reads as `None` (no rows); ticket 10 covers its first add.
pub fn get_server_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<Option<Vec<String>>> {
    let mut stmt = conn.prepare(
        "SELECT track_id FROM playlist_snapshots
         WHERE server_id = ?1 AND playlist_id = ?2 ORDER BY position",
    )?;
    let ids: Vec<String> = stmt
        .query_map(rusqlite::params![server_id, playlist_id], |r| r.get(0))?
        .collect::<Result<_, _>>()?;
    if ids.is_empty() {
        Ok(None)
    } else {
        Ok(Some(ids))
    }
}

pub fn clear_server_snapshot(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_snapshots WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    Ok(())
}

pub fn refresh_song_count(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE playlists SET song_count = (
             SELECT COUNT(*) FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2
         ) WHERE server_id = ?1 AND id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    Ok(())
}
