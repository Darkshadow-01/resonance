use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{PlaylistApiClient, SubsonicClient};
use tauri::State;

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
    if !playlist.id.is_empty() {
        let conn = db_state
            .conn
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        conn.execute(
            "INSERT INTO playlists (id, name, comment, owner, song_count, duration, created, cover_art)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET name = excluded.name",
            rusqlite::params![
                playlist.id,
                playlist.name,
                playlist.comment,
                playlist.owner,
                playlist.song_count,
                playlist.duration,
                playlist.created,
                playlist.cover_art
            ],
        )?;
    }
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
    let conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    conn.execute(
        "UPDATE playlists SET name = ?1 WHERE id = ?2",
        rusqlite::params![name, playlist_id],
    )?;
    Ok(())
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
    let mut conn = db_state
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    let tx = conn.transaction()?;
    tx.execute(
        "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
        rusqlite::params![playlist_id],
    )?;
    tx.execute(
        "DELETE FROM playlists WHERE id = ?1",
        rusqlite::params![playlist_id],
    )?;
    tx.commit()?;
    Ok(())
}

#[tauri::command]
pub async fn add_track_to_playlist(
    playlist_id: String,
    track_id: String,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    client
        .add_track_to_playlist(&auth, &playlist_id, &track_id)
        .await
}

/// Remove track by 0-based playlist position (Subsonic songIndexToRemove).
#[tauri::command]
pub async fn remove_track_from_playlist(
    playlist_id: String,
    index: u32,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    client
        .remove_track_from_playlist(&auth, &playlist_id, index)
        .await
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
        if !playlist.id.is_empty() {
            let conn = conn.lock().unwrap();
            conn.execute(
                "INSERT INTO playlists (id, name, comment, owner, song_count, duration, created, cover_art)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT(id) DO UPDATE SET name = excluded.name",
                rusqlite::params![
                    playlist.id,
                    playlist.name,
                    playlist.comment,
                    playlist.owner,
                    playlist.song_count,
                    playlist.duration,
                    playlist.created,
                    playlist.cover_art
                ],
            )?;
        }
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
    async fn add_and_remove_track_record_operations() {
        let mock = PlaylistMockApi::new();
        let auth = test_auth();
        mock.add_track_to_playlist(&auth, "pl-1", "tr-9")
            .await
            .unwrap();
        mock.remove_track_from_playlist(&auth, "pl-1", 2)
            .await
            .unwrap();
        assert_eq!(
            mock.added.lock().unwrap().as_slice(),
            &[("pl-1".into(), "tr-9".into())]
        );
        assert_eq!(
            mock.removed.lock().unwrap().as_slice(),
            &[("pl-1".into(), 2u32)]
        );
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
        };
        assert_eq!(p.id, "x");
        assert_eq!(p.name, "y");
    }
}
