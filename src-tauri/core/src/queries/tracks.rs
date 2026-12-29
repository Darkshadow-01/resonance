use crate::db::DbState;
use crate::error::AppResult;
use rusqlite::Row;
use serde::Serialize;

#[derive(Clone, Serialize, Debug)]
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
    /// Ticket 35: 1..=5 server rating, `NULL` = unrated (rating 0 clears).
    pub rating: Option<i32>,
    /// OpenSubsonic source fidelity fields (optional).
    pub bit_depth: Option<i32>,
    pub sampling_rate: Option<i32>,
    pub channel_count: Option<i32>,
    pub suffix: Option<String>,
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
        rating: row.get(19)?,
        bit_depth: row.get(20)?,
        sampling_rate: row.get(21)?,
        channel_count: row.get(22)?,
        suffix: row.get(23)?,
    })
}

pub async fn get_tracks_by_album(album_id: String, db_state: &DbState) -> AppResult<Vec<TrackRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_tracks_by_album_inner(&conn, &sid, &album_id)
}

/// One local track by id for the active server. Used as the offline fallback
/// for `/track/[id]` when the server lookup fails.
pub async fn get_track_by_id(track_id: String, db_state: &DbState) -> AppResult<Option<TrackRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_track_by_id_inner(&conn, &sid, &track_id)
}

pub(crate) fn get_track_by_id_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    track_id: &str,
) -> AppResult<Option<TrackRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix
         FROM tracks WHERE server_id = ?1 AND id = ?2",
    )?;
    let mut rows = stmt.query_map(rusqlite::params![server_id, track_id], map_track)?;
    Ok(rows.next().transpose()?)
}

pub(crate) fn get_tracks_by_album_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    album_id: &str,
) -> AppResult<Vec<TrackRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix
         FROM tracks WHERE server_id = ?1 AND album_id = ?2 ORDER BY track ASC",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![server_id, album_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// The ReplayGain tags of one track, as the server supplied them.
///
/// Narrow on purpose: the decision is the core's, and the shell asks for the
/// tags of one track to decide with. `None` when the track is not in the
/// local store — a file the listener added by hand, say — and no tags means
/// no gain.
pub async fn get_track_replay_gain_tags(
    track_id: String,
    db_state: &DbState,
) -> AppResult<Option<crate::audio::dsp::ReplayGainTags>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    let mut stmt = conn.prepare(
        "SELECT track_gain, album_gain, track_peak, album_peak FROM tracks
         WHERE server_id = ?1 AND id = ?2",
    )?;
    let mut rows = stmt.query(rusqlite::params![sid, track_id])?;
    let Some(row) = rows.next()? else {
        return Ok(None);
    };
    Ok(Some(crate::audio::dsp::ReplayGainTags {
        track_gain: row.get(0)?,
        album_gain: row.get(1)?,
        track_peak: row.get(2)?,
        album_peak: row.get(3)?,
    }))
}

pub async fn get_playlist_tracks(
    playlist_id: String,
    db_state: &DbState,
    auth_state: Option<&crate::subsonic_client::AuthConfig>,
    client: &crate::subsonic_client::SubsonicClient,
) -> AppResult<Vec<TrackRow>> {
    let sid = db_state.active_server_id()?;
    // Ticket 36: a server-declared smart playlist re-fetches its snapshot on
    // open (the server is the only rule engine). Any failure — offline, auth,
    // unsupported — falls back to the last local snapshot, never an error.
    let auth = auth_state;
    refresh_if_smart(client, auth, &db_state.conn, &sid, &playlist_id).await;
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    get_playlist_tracks_inner(&conn, &sid, &playlist_id)
}

/// Refresh a smart playlist's local snapshot from the server (`getPlaylist`).
/// No-op for regular playlists or when the snapshot write fails — the caller
/// then serves the last local snapshot (graceful offline behavior, mirroring
/// the sync delta path). Locks are only held for the short DB operations,
/// never across the HTTP await.
pub(crate) async fn refresh_if_smart<C: crate::subsonic_client::SyncApiClient>(
    client: &C,
    auth: Option<&crate::subsonic_client::AuthConfig>,
    conn: &std::sync::Mutex<rusqlite::Connection>,
    server_id: &str,
    playlist_id: &str,
) {
    let smart = {
        let Ok(c) = conn.lock() else { return };
        c.query_row(
            "SELECT smart FROM playlists WHERE server_id = ?1 AND id = ?2",
            rusqlite::params![server_id, playlist_id],
            |r| r.get::<_, i64>(0),
        )
        .map(|v| v != 0)
        .unwrap_or(false)
    };
    if !smart {
        return;
    }
    let Some(auth) = auth else { return };
    let entries = match client.get_playlist(auth, playlist_id).await {
        Ok(v) => v,
        Err(e) => {
            tracing::warn!(target: "playlist", playlist_id, error = %e, "smart playlist refresh failed; serving local snapshot");
            return;
        }
    };
    let Ok(c) = conn.lock() else { return };
    if let Err(e) = crate::queries::replace_playlist_snapshot(&c, server_id, playlist_id, &entries)
    {
        tracing::warn!(target: "playlist", playlist_id, error = %e, "smart playlist snapshot write failed; serving local snapshot");
    }
    // Ticket 09: keep the conflict baseline in step with the rows above.
    let ids: Vec<String> = entries.iter().map(|e| e.id.clone()).collect();
    if let Err(e) = crate::queries::replace_server_snapshot(&c, server_id, playlist_id, &ids) {
        tracing::warn!(target: "playlist", playlist_id, error = %e, "smart playlist baseline write failed");
    }
}

pub(crate) fn get_playlist_tracks_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<Vec<TrackRow>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.title, t.album, t.artist, t.track, t.year, t.genre, t.cover_art,
                t.size, t.duration, t.bit_rate, t.path, t.album_id, t.artist_id, t.starred,
                t.track_gain, t.album_gain, t.track_peak, t.album_peak, t.rating,
                t.bit_depth, t.sampling_rate, t.channel_count, t.suffix
         FROM playlist_tracks pt
         JOIN tracks t ON t.server_id = pt.server_id AND t.id = pt.track_id
         WHERE pt.server_id = ?1 AND pt.playlist_id = ?2
         ORDER BY pt.position ASC",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![server_id, playlist_id], map_track)?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Row for the offline "Recently Played" shelf (ticket 17).
///
/// Deliberately NOT `TrackRow`: that struct mirrors the full tracks schema
/// and is mapped by `queries/search.rs` (out of scope for this ticket) —
/// extending it would ripple there for no gain. This row carries only what
/// the shelf renders plus the play stats.
#[derive(Serialize, Debug, PartialEq)]
pub struct PlayedTrackRow {
    pub id: String,
    pub title: String,
    pub album: Option<String>,
    pub artist: Option<String>,
    pub cover_art: Option<String>,
    pub duration: i32,
    pub play_count: i64,
    pub last_played_at: Option<String>,
}

/// Most recently played local tracks of the ACTIVE server, newest first.
/// `limit` defaults to 50, hard-clamped to `LIST_PAGE_MAX`.
pub async fn get_recently_played(
    db_state: &DbState,
    limit: Option<u64>,
) -> AppResult<Vec<PlayedTrackRow>> {
    let conn = db_state
        .reader
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let sid = db_state.active_server_id()?;
    get_recently_played_inner(&conn, &sid, limit)
}

pub(crate) fn get_recently_played_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    limit: Option<u64>,
) -> AppResult<Vec<PlayedTrackRow>> {
    let limit = limit.unwrap_or(50).clamp(1, super::LIST_PAGE_MAX) as i64;
    let mut stmt = conn.prepare(
        "SELECT id, title, album, artist, cover_art, duration, play_count, last_played_at
         FROM tracks
         WHERE server_id = ?1 AND last_played_at IS NOT NULL
         ORDER BY last_played_at DESC, rowid DESC
         LIMIT ?2",
    )?;
    let rows = stmt
        .query_map(rusqlite::params![server_id, limit], |row| {
            Ok(PlayedTrackRow {
                id: row.get(0)?,
                title: row.get(1)?,
                album: row.get(2)?,
                artist: row.get(3)?,
                cover_art: row.get(4)?,
                duration: row.get(5)?,
                play_count: row.get(6)?,
                last_played_at: row.get(7)?,
            })
        })?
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
            .prepare("SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating, bit_depth, sampling_rate, channel_count, suffix FROM tracks WHERE id = 'tr-1'")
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
        let rows = get_tracks_by_album_inner(&conn, "", "al-1").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Paranoid Android");
        assert_eq!(rows[1].title, "Let Down");
    }

    /// P1-3: album track listings must ride the composite index
    /// `(server_id, album_id, track)` — index seek plus in-index order, never a
    /// partition scan followed by a temp b-tree sort.
    #[test]
    fn album_tracks_plan_uses_composite_index() {
        let conn = db::in_memory_db();
        for i in 0..40 {
            conn.execute(
                "INSERT INTO artists (id, name) VALUES (?1, ?2)",
                rusqlite::params![format!("ar-{i}"), format!("Artist {i}")],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO albums (id, name, artist, artist_id) VALUES (?1, ?2, ?3, ?4)",
                rusqlite::params![
                    format!("al-{i}"),
                    format!("Album {i}"),
                    format!("Artist {i}"),
                    format!("ar-{i}")
                ],
            )
            .unwrap();
        }
        for i in 0..300 {
            conn.execute(
                "INSERT INTO tracks (id, title, duration, album_id, artist_id)
                 VALUES (?1, ?2, 200, ?3, ?4)",
                rusqlite::params![
                    format!("tr-{i}"),
                    format!("Song {i}"),
                    format!("al-{}", i % 40),
                    format!("ar-{}", i % 40)
                ],
            )
            .unwrap();
        }
        let sql = "SELECT id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak, rating
         FROM tracks WHERE server_id = ?1 AND album_id = ?2 ORDER BY track ASC";
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let plan: String = stmt
            .query_map(["", "al-1"], |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("AFTER[album-tracks]: {plan}");
        assert!(
            !plan.contains("SCAN tracks"),
            "album tracks full-scan: {plan}"
        );
        assert!(
            plan.contains("idx_tracks_server_album"),
            "album tracks miss idx_tracks_server_album: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "album tracks still sort: {plan}"
        );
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
        let rows = get_playlist_tracks_inner(&conn, "", "pl-1").unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Let Down");
        assert_eq!(rows[1].title, "Paranoid Android");
    }

    /// Ticket 17: recently-played orders newest first, excludes never-played
    /// rows, honours the limit (0 clamps to 1), and stays inside its server
    /// partition.
    #[test]
    fn recently_played_orders_by_recency_and_limits() {
        let conn = db::in_memory_db();
        conn.execute_batch(
            "INSERT INTO tracks (id, server_id, title, duration, play_count, last_played_at) VALUES
                ('t-old', '', 'Old', 100, 5, '2024-06-01 09:00:00'),
                ('t-new', '', 'New', 100, 1, '2024-06-03 09:00:00'),
                ('t-mid', '', 'Mid', 100, 2, '2024-06-02 09:00:00'),
                ('t-none', '', 'Never', 100, 0, NULL);",
        )
        .unwrap();

        let rows = get_recently_played_inner(&conn, "", None).unwrap();
        assert_eq!(rows.len(), 3, "never-played rows must be excluded");
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, vec!["t-new", "t-mid", "t-old"]);
        assert_eq!(rows[0].play_count, 1);
        assert_eq!(
            rows[0].last_played_at.as_deref(),
            Some("2024-06-03 09:00:00")
        );

        let rows = get_recently_played_inner(&conn, "", Some(2)).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].id, "t-new");
        assert_eq!(rows[1].id, "t-mid");
        // 0 (or negative) clamps to 1 — never an empty page.
        assert_eq!(
            get_recently_played_inner(&conn, "", Some(0)).unwrap().len(),
            1
        );

        // Another server's plays never leak into this partition.
        conn.execute(
            "INSERT INTO tracks (id, server_id, title, duration, play_count, last_played_at)
             VALUES ('x1', 'srv-b', 'X', 100, 9, '2024-07-01 00:00:00')",
            [],
        )
        .unwrap();
        assert_eq!(get_recently_played_inner(&conn, "", None).unwrap().len(), 3);
        let b = get_recently_played_inner(&conn, "srv-b", None).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].id, "x1");
    }

    /// Ticket 17: the shelf query must ride `idx_tracks_server_last_played`
    /// — index seek plus in-index (reverse) order, no scan, no temp sort.
    #[test]
    fn recently_played_plan_uses_recency_index() {
        let conn = db::in_memory_db();
        for i in 0..300 {
            conn.execute(
                "INSERT INTO tracks (id, server_id, title, duration, last_played_at)
                 VALUES (?1, 'srv-a', ?2, 200, ?3)",
                rusqlite::params![
                    format!("tr-{i}"),
                    format!("Song {i}"),
                    format!("2024-06-{:02} 10:00:00", (i % 28) + 1)
                ],
            )
            .unwrap();
        }
        let sql = "SELECT id, title, album, artist, cover_art, duration, play_count, last_played_at
         FROM tracks
         WHERE server_id = ?1 AND last_played_at IS NOT NULL
         ORDER BY last_played_at DESC, rowid DESC
         LIMIT ?2";
        let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
        let plan: String = stmt
            .query_map(rusqlite::params!["srv-a", 50], |r| r.get::<_, String>(3))
            .unwrap()
            .map(|r| r.unwrap())
            .collect::<Vec<_>>()
            .join(" | ");
        eprintln!("AFTER[recently-played]: {plan}");
        assert!(
            plan.contains("idx_tracks_server_last_played"),
            "recently-played missed the recency index: {plan}"
        );
        assert!(
            !plan.contains("SCAN tracks"),
            "recently-played full-scans tracks: {plan}"
        );
        assert!(
            !plan.contains("TEMP B-TREE"),
            "recently-played sorts instead of using index order: {plan}"
        );
    }

    // --- ticket 36: smart playlist refresh on open -------------------------

    fn entry(id: &str, title: &str) -> crate::subsonic_client::AlbumSong {
        crate::subsonic_client::AlbumSong {
            id: id.into(),
            title: title.into(),
            album: None,
            artist: None,
            track: None,
            year: None,
            genre: None,
            cover_art: None,
            size: None,
            duration: Some(100),
            bit_rate: None,
            path: None,
            album_id: None,
            artist_id: None,
            starred: None,
            replay_gain: None,
            user_rating: None,
            ..Default::default()
        }
    }

    /// Seed a playlist with one local (stale) track; `smart` controls the
    /// server-declared flag.
    fn seed_stale_snapshot(conn: &std::sync::Mutex<rusqlite::Connection>, sid: &str, smart: i64) {
        let c = conn.lock().unwrap();
        c.execute(
            "INSERT INTO playlists (server_id, id, name, smart) VALUES (?1, 'p1', 'Mix', ?2)",
            rusqlite::params![sid, smart],
        )
        .unwrap();
        c.execute(
            "INSERT INTO tracks (server_id, id, title, duration) VALUES (?1, 'old', 'Old', 100)",
            [sid],
        )
        .unwrap();
        c.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
             VALUES (?1, 'p1', 'old', 0)",
            [sid],
        )
        .unwrap();
        crate::queries::replace_server_snapshot(&c, sid, "p1", &["old".to_string()]).unwrap();
    }

    fn snapshot_ids(conn: &std::sync::Mutex<rusqlite::Connection>, sid: &str) -> Vec<String> {
        let c = conn.lock().unwrap();
        let mut stmt = c
            .prepare(
                "SELECT track_id FROM playlist_tracks
                 WHERE server_id = ?1 AND playlist_id = 'p1' ORDER BY position",
            )
            .unwrap();
        stmt.query_map([sid], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect()
    }

    #[tokio::test]
    async fn refresh_smart_replaces_snapshot_from_server() {
        use crate::test_helpers::shared::{in_memory_db, test_auth};
        let conn = in_memory_db();
        let auth = test_auth();
        let sid = auth.server_id();
        seed_stale_snapshot(&conn, &sid, 1);
        let entries = vec![entry("t-a", "A"), entry("t-b", "B")];
        let mock = crate::test_helpers::sync_mocks::SyncMockApi {
            playlist_entries: [("p1".to_string(), entries)].into_iter().collect(),
            ..crate::test_helpers::sync_mocks::SyncMockApi::empty()
        };

        super::refresh_if_smart(&mock, Some(&auth), &conn, &sid, "p1").await;

        assert_eq!(snapshot_ids(&conn, &sid), ["t-a", "t-b"]);
        // Ticket 09: the same server response is the conflict baseline.
        assert_eq!(
            crate::queries::get_server_snapshot(&conn.lock().unwrap(), &sid, "p1").unwrap(),
            Some(vec!["t-a".to_string(), "t-b".to_string()])
        );
        let count: i64 = {
            let c = conn.lock().unwrap();
            c.query_row(
                "SELECT song_count FROM playlists WHERE server_id = ?1 AND id = 'p1'",
                [&sid],
                |r| r.get(0),
            )
            .unwrap()
        };
        assert_eq!(count, 2);
    }

    #[tokio::test]
    async fn refresh_regular_playlist_leaves_snapshot_untouched() {
        use crate::test_helpers::shared::{in_memory_db, test_auth};
        let conn = in_memory_db();
        let auth = test_auth();
        let sid = auth.server_id();
        seed_stale_snapshot(&conn, &sid, 0); // NOT smart
        let entries = vec![entry("t-a", "A")];
        let mock = crate::test_helpers::sync_mocks::SyncMockApi {
            playlist_entries: [("p1".to_string(), entries)].into_iter().collect(),
            ..crate::test_helpers::sync_mocks::SyncMockApi::empty()
        };

        super::refresh_if_smart(&mock, Some(&auth), &conn, &sid, "p1").await;

        // A fetch would have replaced the snapshot with t-a.
        assert_eq!(snapshot_ids(&conn, &sid), ["old"]);
        // Ticket 09: the persisted baseline is equally untouched.
        assert_eq!(
            crate::queries::get_server_snapshot(&conn.lock().unwrap(), &sid, "p1").unwrap(),
            Some(vec!["old".to_string()])
        );
    }

    #[tokio::test]
    async fn refresh_offline_serves_last_local_snapshot() {
        use crate::test_helpers::shared::{in_memory_db, test_auth};
        let conn = in_memory_db();
        let auth = test_auth();
        let sid = auth.server_id();
        seed_stale_snapshot(&conn, &sid, 1);
        let mock = crate::test_helpers::sync_mocks::SyncMockApi {
            fail_get_playlist: true,
            ..crate::test_helpers::sync_mocks::SyncMockApi::empty()
        };

        super::refresh_if_smart(&mock, Some(&auth), &conn, &sid, "p1").await;

        // The local snapshot survives the failed refresh.
        assert_eq!(snapshot_ids(&conn, &sid), ["old"]);
    }

    #[tokio::test]
    async fn refresh_without_auth_serves_local_snapshot() {
        use crate::test_helpers::shared::{in_memory_db, test_auth};
        let conn = in_memory_db();
        let auth = test_auth();
        let sid = auth.server_id();
        seed_stale_snapshot(&conn, &sid, 1);
        let mock = crate::test_helpers::sync_mocks::SyncMockApi::empty();

        super::refresh_if_smart(&mock, None, &conn, &sid, "p1").await;

        assert_eq!(snapshot_ids(&conn, &sid), ["old"]);
    }
}
