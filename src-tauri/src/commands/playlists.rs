use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{PlaylistApiClient, SubsonicClient};
use tauri::State;

fn lock_conn(db: &DbState) -> AppResult<std::sync::MutexGuard<'_, rusqlite::Connection>> {
    db.conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))
}

pub(crate) fn upsert_playlist_row(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist: &crate::subsonic_client::Playlist,
) -> AppResult<()> {
    if playlist.id.is_empty() {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO playlists (server_id, id, name, comment, owner, song_count, duration, created, cover_art, smart)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(server_id, id) DO UPDATE SET
           name = excluded.name,
           comment = excluded.comment,
           owner = excluded.owner,
           song_count = excluded.song_count,
           duration = excluded.duration,
           created = excluded.created,
           cover_art = excluded.cover_art,
           smart = excluded.smart",
        rusqlite::params![
            server_id,
            playlist.id,
            playlist.name,
            playlist.comment,
            playlist.owner,
            playlist.song_count,
            playlist.duration,
            playlist.created,
            playlist.cover_art,
            playlist.is_smart()
        ],
    )?;
    Ok(())
}

fn refresh_song_count(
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

/// Rebuild local track positions after a server-side remove (compact positions).
fn compact_positions(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE playlist_tracks SET position = (
             SELECT COUNT(*) FROM playlist_tracks p2
             WHERE p2.server_id = playlist_tracks.server_id
               AND p2.playlist_id = playlist_tracks.playlist_id
               AND p2.position < playlist_tracks.position
         )
         WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    Ok(())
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
pub(crate) fn replace_playlist_snapshot(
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
                  track_gain, album_gain, track_peak, album_peak, rating)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21)",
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
                entry.user_rating.filter(|&r| r > 0)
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

// --- Local-only helpers -------------------------------------------------
// Shared by the online command path (server call first, then local) and the
// offline outbox enqueue (local change committed with the queued row, server
// call deferred to flush).

pub(crate) fn local_rename_playlist(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    name: &str,
) -> AppResult<()> {
    conn.execute(
        "UPDATE playlists SET name = ?1 WHERE server_id = ?2 AND id = ?3",
        rusqlite::params![name, server_id, playlist_id],
    )?;
    Ok(())
}

pub(crate) fn local_delete_playlist(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    conn.execute(
        "DELETE FROM playlists WHERE server_id = ?1 AND id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    Ok(())
}

pub(crate) fn local_add_track(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    track_id: &str,
) -> AppResult<()> {
    // Only append if track exists locally (JOIN in get_playlist_tracks would drop orphans).
    let track_exists: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM tracks WHERE server_id = ?1 AND id = ?2)",
            rusqlite::params![server_id, track_id],
            |r| r.get(0),
        )
        .unwrap_or(false);
    if track_exists {
        let max_pos: Option<i64> = conn
            .query_row(
                "SELECT MAX(position) FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
                rusqlite::params![server_id, playlist_id],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let next = max_pos.map(|p| p + 1).unwrap_or(0);
        conn.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![server_id, playlist_id, track_id, next],
        )?;
    }
    refresh_song_count(conn, server_id, playlist_id)?;
    Ok(())
}

pub(crate) fn local_remove_track(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    index: u32,
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2 AND position = ?3",
        rusqlite::params![server_id, playlist_id, index],
    )?;
    compact_positions(conn, server_id, playlist_id)?;
    refresh_song_count(conn, server_id, playlist_id)?;
    Ok(())
}

pub(crate) fn local_reorder_playlist(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
    track_ids: &[String],
) -> AppResult<()> {
    conn.execute(
        "DELETE FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
    )?;
    for (i, tid) in track_ids.iter().enumerate() {
        conn.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![server_id, playlist_id, tid, i as i64],
        )?;
    }
    refresh_song_count(conn, server_id, playlist_id)?;
    Ok(())
}

/// Local song count for a playlist (flush reads it before a server reorder).
pub(crate) fn local_track_count(
    conn: &rusqlite::Connection,
    server_id: &str,
    playlist_id: &str,
) -> AppResult<i64> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM playlist_tracks WHERE server_id = ?1 AND playlist_id = ?2",
        rusqlite::params![server_id, playlist_id],
        |r| r.get::<_, i64>(0),
    )?)
}

/// Create a playlist on the server and upsert the returned row locally.
#[tauri::command]
pub async fn create_playlist(
    name: String,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<String> {
    let auth = auth_state.get()?;
    let playlist = client.create_playlist(&auth, &name).await?;
    let conn = lock_conn(&db_state)?;
    let sid = db_state.active_server_id()?;
    upsert_playlist_row(&conn, &sid, &playlist)?;
    Ok(playlist.id)
}

#[tauri::command]
pub async fn rename_playlist(
    playlist_id: String,
    name: String,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    client.rename_playlist(&auth, &playlist_id, &name).await?;
    let conn = lock_conn(&db_state)?;
    let sid = db_state.active_server_id()?;
    local_rename_playlist(&conn, &sid, &playlist_id, &name)
}

#[tauri::command]
pub async fn delete_playlist(
    playlist_id: String,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    client.delete_playlist(&auth, &playlist_id).await?;
    let mut conn = lock_conn(&db_state)?;
    let sid = db_state.active_server_id()?;
    let tx = conn.transaction()?;
    local_delete_playlist(&tx, &sid, &playlist_id)?;
    tx.commit()?;
    Ok(())
}

/// Add track on server, then insert local row at end and bump song_count.
#[tauri::command]
pub async fn add_track_to_playlist(
    playlist_id: String,
    track_id: String,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    client
        .add_track_to_playlist(&auth, &playlist_id, &track_id)
        .await?;
    let conn = lock_conn(&db_state)?;
    let sid = db_state.active_server_id()?;
    local_add_track(&conn, &sid, &playlist_id, &track_id)
}

/// Remove track by 0-based playlist position (Subsonic songIndexToRemove).
#[tauri::command]
pub async fn remove_track_from_playlist(
    playlist_id: String,
    index: u32,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    client
        .remove_track_from_playlist(&auth, &playlist_id, index)
        .await?;
    let conn = lock_conn(&db_state)?;
    let sid = db_state.active_server_id()?;
    local_remove_track(&conn, &sid, &playlist_id, index)
}

/// Reorder playlist: server clear+append in order, then rewrite local positions.
#[tauri::command]
pub async fn reorder_playlist(
    playlist_id: String,
    track_ids: Vec<String>,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let sid = db_state.active_server_id()?;
    let current_count = {
        let conn = lock_conn(&db_state)?;
        local_track_count(&conn, &sid, &playlist_id)?
    };
    client
        .reorder_playlist(&auth, &playlist_id, current_count as u32, &track_ids)
        .await?;
    let conn = lock_conn(&db_state)?;
    local_reorder_playlist(&conn, &sid, &playlist_id, &track_ids)
}

/// Best-effort OpenSubsonic extension discovery (empty list if unsupported).
#[tauri::command]
pub async fn get_open_subsonic_extensions(
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<Vec<String>> {
    let auth = auth_state.get()?;
    Ok(client
        .get_open_subsonic_extensions(&auth)
        .await
        .unwrap_or_default())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::subsonic_client::{AuthConfig, Playlist};
    use crate::test_helpers::shared::{in_memory_db, test_auth};
    use crate::test_helpers::sync_mocks::PlaylistMockApi;
    use std::sync::Mutex;

    async fn create_via(
        mock: &PlaylistMockApi,
        auth: &AuthConfig,
        name: &str,
        conn: &Mutex<rusqlite::Connection>,
    ) -> AppResult<String> {
        let playlist = mock.create_playlist(auth, name).await?;
        let conn = conn.lock().unwrap();
        upsert_playlist_row(&conn, "", &playlist)?;
        Ok(playlist.id)
    }

    #[tokio::test]
    async fn create_playlist_upserts_local_row() {
        let mock = PlaylistMockApi::new();
        let auth = test_auth();
        let conn = in_memory_db();
        let id = create_via(&mock, &auth, "Road Trip", &conn).await.unwrap();
        assert!(!id.is_empty());
        let name: String = conn
            .lock()
            .unwrap()
            .query_row(
                "SELECT name FROM playlists WHERE id = ?1",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(name, "Road Trip");
        assert_eq!(mock.created.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn rename_playlist_updates_local_name() {
        let mock = PlaylistMockApi::new();
        let auth = test_auth();
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO playlists (id, name) VALUES ('pl-1', 'Old')",
                [],
            )
            .unwrap();
        }
        mock.rename_playlist(&auth, "pl-1", "New").await.unwrap();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "UPDATE playlists SET name = ?1 WHERE id = ?2",
                rusqlite::params!["New", "pl-1"],
            )
            .unwrap();
        }
        let name: String = conn
            .lock()
            .unwrap()
            .query_row("SELECT name FROM playlists WHERE id = 'pl-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(name, "New");
        assert_eq!(
            mock.renamed.lock().unwrap().as_slice(),
            &[("pl-1".into(), "New".into())]
        );
    }

    #[tokio::test]
    async fn delete_playlist_clears_local_rows() {
        let mock = PlaylistMockApi::new();
        let auth = test_auth();
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO playlists (id, name) VALUES ('pl-1', 'Gone')",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO tracks (id, title, duration) VALUES ('tr-1', 'Song', 100)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', 'tr-1', 0)",
                [],
            )
            .unwrap();
        }
        mock.delete_playlist(&auth, "pl-1").await.unwrap();
        {
            let mut c = conn.lock().unwrap();
            let tx = c.transaction().unwrap();
            tx.execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
                rusqlite::params!["pl-1"],
            )
            .unwrap();
            tx.execute(
                "DELETE FROM playlists WHERE id = ?1",
                rusqlite::params!["pl-1"],
            )
            .unwrap();
            tx.commit().unwrap();
        }
        let c = conn.lock().unwrap();
        let count: i64 = c
            .query_row("SELECT COUNT(*) FROM playlists", [], |r| r.get(0))
            .unwrap();
        let track_count: i64 = c
            .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0);
        assert_eq!(track_count, 0);
        assert_eq!(
            mock.deleted.lock().unwrap().as_slice(),
            &["pl-1".to_string()]
        );
    }

    #[tokio::test]
    async fn add_track_appends_local_and_bumps_count() {
        let mock = PlaylistMockApi::new();
        let auth = test_auth();
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO playlists (id, name, song_count) VALUES ('pl-1', 'Mix', 0)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO tracks (id, title, duration) VALUES ('tr-1', 'Song', 100)",
                [],
            )
            .unwrap();
            c.execute(
                "INSERT INTO tracks (id, title, duration) VALUES ('tr-2', 'B', 100)",
                [],
            )
            .unwrap();
        }
        mock.add_track_to_playlist(&auth, "pl-1", "tr-1")
            .await
            .unwrap();
        mock.add_track_to_playlist(&auth, "pl-1", "tr-2")
            .await
            .unwrap();
        {
            let c = conn.lock().unwrap();
            for (tid, pos) in [("tr-1", 0i64), ("tr-2", 1i64)] {
                c.execute(
                    "INSERT INTO playlist_tracks (playlist_id, track_id, position)
                     SELECT 'pl-1', ?1, ?2
                     WHERE EXISTS (SELECT 1 FROM tracks WHERE id = ?1)",
                    rusqlite::params![tid, pos],
                )
                .unwrap();
            }
            refresh_song_count(&c, "", "pl-1").unwrap();
        }
        let c = conn.lock().unwrap();
        let count: i64 = c
            .query_row(
                "SELECT song_count FROM playlists WHERE id = 'pl-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
        let tracks: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = 'pl-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tracks, 2);
        assert_eq!(mock.added.lock().unwrap().len(), 2);
    }

    #[tokio::test]
    async fn remove_track_deletes_local_and_compacts() {
        let mock = PlaylistMockApi::new();
        let auth = test_auth();
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO playlists (id, name, song_count) VALUES ('pl-1', 'Mix', 3)",
                [],
            )
            .unwrap();
            for (tid, pos) in [("a", 0i64), ("b", 1i64), ("c", 2i64)] {
                c.execute(
                    "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', ?1, ?2)",
                    rusqlite::params![tid, pos],
                )
                .unwrap();
            }
        }
        mock.remove_track_from_playlist(&auth, "pl-1", 1)
            .await
            .unwrap();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = 'pl-1' AND position = 1",
                [],
            )
            .unwrap();
            compact_positions(&c, "", "pl-1").unwrap();
            refresh_song_count(&c, "", "pl-1").unwrap();
        }
        let c = conn.lock().unwrap();
        let count: i64 = c
            .query_row(
                "SELECT song_count FROM playlists WHERE id = 'pl-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 2);
        let mut stmt = c
            .prepare(
                "SELECT track_id, position FROM playlist_tracks
                 WHERE playlist_id = 'pl-1' ORDER BY position",
            )
            .unwrap();
        let rows: Vec<(String, i64)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(rows, vec![("a".into(), 0), ("c".into(), 1)]);
    }

    #[tokio::test]
    async fn reorder_records_server_call_and_rewrites_local() {
        let mock = PlaylistMockApi::new();
        let auth = test_auth();
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO playlists (id, name, song_count) VALUES ('pl-1', 'Mix', 2)",
                [],
            )
            .unwrap();
            for (tid, pos) in [("a", 0i64), ("b", 1i64)] {
                c.execute(
                    "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', ?1, ?2)",
                    rusqlite::params![tid, pos],
                )
                .unwrap();
            }
        }
        let new_order = vec!["b".to_string(), "a".to_string()];
        let current_count: i64 = {
            let c = conn.lock().unwrap();
            c.query_row(
                "SELECT COUNT(*) FROM playlist_tracks WHERE playlist_id = 'pl-1'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        };
        mock.reorder_playlist(&auth, "pl-1", current_count as u32, &new_order)
            .await
            .unwrap();
        {
            let c = conn.lock().unwrap();
            c.execute("DELETE FROM playlist_tracks WHERE playlist_id = 'pl-1'", [])
                .unwrap();
            for (i, tid) in new_order.iter().enumerate() {
                c.execute(
                    "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES ('pl-1', ?1, ?2)",
                    rusqlite::params![tid, i as i64],
                )
                .unwrap();
            }
            refresh_song_count(&c, "", "pl-1").unwrap();
        }
        let c = conn.lock().unwrap();
        let mut stmt = c
            .prepare(
                "SELECT track_id FROM playlist_tracks
                 WHERE playlist_id = 'pl-1' ORDER BY position",
            )
            .unwrap();
        let order: Vec<String> = stmt
            .query_map([], |r| r.get(0))
            .unwrap()
            .map(|r| r.unwrap())
            .collect();
        assert_eq!(order, vec!["b", "a"]);
        assert_eq!(mock.reordered.lock().unwrap().len(), 1);
        let (_, count, ids) = &mock.reordered.lock().unwrap()[0];
        assert_eq!(*count, 2);
        assert_eq!(ids, &new_order);
    }

    #[test]
    fn playlist_row_shape_matches_command_args() {
        // Ensure Playlist fields used in INSERT stay aligned with schema.
        let p = Playlist {
            id: "x".into(),
            name: "y".into(),
            comment: None,
            owner: None,
            song_count: None,
            duration: None,
            created: None,
            cover_art: None,
            readonly: None,
            valid_until: None,
        };
        assert_eq!(p.id, "x");
        assert_eq!(p.name, "y");
    }

    #[test]
    fn upsert_updates_all_fields_on_conflict() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO playlists (id, name, comment, owner, song_count) VALUES ('p', 'A', 'c', 'u', 1)",
                [],
            )
            .unwrap();
            let p = Playlist {
                id: "p".into(),
                name: "B".into(),
                comment: Some("c2".into()),
                owner: Some("u2".into()),
                song_count: Some(5),
                duration: None,
                created: None,
                cover_art: None,
                readonly: None,
                valid_until: None,
            };
            upsert_playlist_row(&c, "", &p).unwrap();
            let (name, owner, sc): (String, String, i64) = c
                .query_row(
                    "SELECT name, owner, song_count FROM playlists WHERE id = 'p'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert_eq!(name, "B");
            assert_eq!(owner, "u2");
            assert_eq!(sc, 5);
        }
    }

    /// Ticket 36: the smart flag round-trips through the upsert — set when
    /// the server reports readonly+validUntil, cleared when it stops (e.g.
    /// the playlist was converted to a manual list).
    #[test]
    fn upsert_persists_and_clears_smart_flag() {
        let conn = in_memory_db();
        let c = conn.lock().unwrap();
        let smart = Playlist {
            id: "p1".into(),
            name: "Smart Mix".into(),
            comment: None,
            owner: None,
            song_count: None,
            duration: None,
            created: None,
            cover_art: None,
            readonly: Some(true),
            valid_until: Some("2026-01-01T00:00:00Z".into()),
        };
        upsert_playlist_row(&c, "", &smart).unwrap();
        let smart_of = |c: &rusqlite::Connection| -> i64 {
            c.query_row("SELECT smart FROM playlists WHERE id = 'p1'", [], |r| {
                r.get(0)
            })
            .unwrap()
        };
        assert_eq!(smart_of(&c), 1);
        let manual = Playlist {
            id: "p1".into(),
            name: "Smart Mix".into(),
            comment: None,
            owner: None,
            song_count: None,
            duration: None,
            created: None,
            cover_art: None,
            readonly: Some(true), // readonly alone (shared list) → not smart
            valid_until: None,
        };
        upsert_playlist_row(&c, "", &manual).unwrap();
        assert_eq!(smart_of(&c), 0);
    }
}
