use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::rate_limit::RateLimitState;
use crate::subsonic_client::{AuthConfig, SubsonicClient, SyncApiClient};
use crate::sync_engine::{
    begin_active_sync, request_active_cancel, DeltaSyncResult, SyncEngine, SyncProgressEvent,
};
use tauri::{AppHandle, Emitter, State};

/// Forward one progress event to the webview. A dead listener must never
/// abort the run — the invoke's own result still reports success or failure.
fn emit_progress(app_handle: &AppHandle, progress: SyncProgressEvent) {
    tracing::info!(
        target: "sync",
        phase = ?progress.phase,
        "{}",
        progress.message.as_deref().unwrap_or("sync progress")
    );
    app_handle
        .emit("sync-progress", progress)
        .unwrap_or_default();
}

/// Cancel whatever sync is in flight (the `start_sync { cancel: true }`
/// payload). Returns whether anything was actually running.
fn cancel_active_sync() -> bool {
    let cancelled = request_active_cancel();
    tracing::info!(target: "sync", cancelled, "sync cancel requested");
    cancelled
}

/// Selected library for the active server (`sync_state` key
/// `music_folder_id`); `None` = all libraries (the Subsonic default). A
/// corrupt stored value reads as `None` — requests then go unscoped, which
/// is the safe/correct fallback.
pub(crate) fn read_music_folder(db: &DbState) -> Option<i32> {
    let sid = db.active_server_id().ok()?;
    let conn = db.conn.lock().ok()?;
    conn.query_row(
        "SELECT value FROM sync_state WHERE server_id = ?1 AND key = 'music_folder_id'",
        [&sid],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|v| v.parse().ok())
}

/// Run a delta sync that has claimed the process-wide active-sync slot, so a
/// concurrent `start_sync { cancel: true }` (or a re-invoked sync) can stop it
/// at its next checkpoint. The slot is released when this returns.
///
/// Split out from the command so tests can drive it without a Tauri `State`.
async fn delta_sync_cancellable<C: SyncApiClient>(
    client: &C,
    auth: &AuthConfig,
    conn: &std::sync::Mutex<rusqlite::Connection>,
    on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
) -> AppResult<DeltaSyncResult> {
    let active = begin_active_sync();
    SyncEngine::new(client, auth)
        .with_cancel(active.token())
        .delta_sync(conn, on_progress)
        .await
}

/// The same slot-claiming wrapper as `delta_sync_cancellable`, for the full
/// library resync.
async fn sync_all_cancellable<C: SyncApiClient>(
    client: &C,
    auth: &AuthConfig,
    conn: &std::sync::Mutex<rusqlite::Connection>,
    on_progress: &(dyn Fn(SyncProgressEvent) + Send + Sync),
) -> AppResult<()> {
    let active = begin_active_sync();
    SyncEngine::new(client, auth)
        .with_cancel(active.token())
        .sync_all(conn, on_progress)
        .await
}

#[tauri::command]
pub async fn update_auth(
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    server_url: String,
    username: String,
    token: String,
    salt: String,
) -> AppResult<()> {
    let auth = AuthConfig {
        server_url,
        username,
        token,
        salt,
    };
    // Scope all local DB access to this server; adopt legacy un-scoped rows
    // on first auth after the multi-server migration.
    let sid = if auth.server_url.is_empty() || auth.username.is_empty() {
        String::new()
    } else {
        auth.server_id()
    };
    // shortcut: the id and the auth are two separate locks, so a command
    // starting in this window can pair the new id with the old auth. Accepted
    // as transient — one in-flight read can be mis-scoped, the next command
    // sees both; making it atomic would put one lock on every hot path.
    db_state.set_active_server_id(sid.clone())?;
    if !sid.is_empty() {
        let conn = db_state
            .conn
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        crate::db::backfill_legacy_server_id(&conn, &sid)?;
    }
    auth_state.set(auth)
}

#[tauri::command]
pub async fn run_delta_sync(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, RateLimitState>,
    app_handle: AppHandle,
) -> AppResult<DeltaSyncResult> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    delta_sync_cancellable(&*client, &auth, &db.conn, &|progress| {
        emit_progress(&app_handle, progress)
    })
    .await
}

#[tauri::command]
pub async fn start_sync(
    db_state: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, RateLimitState>,
    app_handle: AppHandle,
    cancel: Option<bool>,
) -> AppResult<()> {
    // `start_sync { cancel: true }` is the UI's stop button: it runs no sync
    // of its own, it just flips the token of the run currently in flight.
    // Unknown to older callers (`invoke('start_sync')`), which keep running.
    if cancel.unwrap_or(false) {
        cancel_active_sync();
        return Ok(());
    }

    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    sync_all_cancellable(&*client, &auth, &db_state.conn, &|progress| {
        emit_progress(&app_handle, progress)
    })
    .await
}

/// Light favorites refresh: getStarred2 reconcile only (no full library scan).
/// Non-fatal on server failure (local stars kept).
#[tauri::command]
pub async fn refresh_starred(
    db_state: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, RateLimitState>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    let engine = SyncEngine::new(&*client, &auth);
    engine
        .sync_starred(&db_state.conn, &|progress| {
            tracing::info!(
                target: "sync",
                phase = ?progress.phase,
                "{}",
                progress.message.as_deref().unwrap_or("sync progress")
            );
        })
        .await
}

/// Ping a Subsonic server to verify connectivity and credentials.
/// Delegates to `SyncApiClient::ping`; the webview never handles credential-bearing URLs.
///
/// This is the login/credential-guessing entry point: the persistent
/// per-(server, user) brute-force brake is checked before the network call
/// and auth failures feed its counters (see `resonance_core::rate_limit` for the
/// honest scope of that brake).
#[tauri::command]
pub async fn ping_server(
    rate_limit: State<'_, RateLimitState>,
    client: State<'_, SubsonicClient>,
    server_url: String,
    username: String,
    token: String,
    salt: String,
) -> AppResult<()> {
    let auth = AuthConfig {
        server_url,
        username,
        token,
        salt,
    };
    let sid = auth.server_id();
    rate_limit.check(&sid, &auth.username)?;

    match client.ping(&auth).await {
        Ok(()) => {
            rate_limit.record_success(&sid, &auth.username);
            Ok(())
        }
        Err(e @ crate::error::AppError::Authentication(_)) => {
            rate_limit.record_failure(&sid, &auth.username);
            Err(e)
        }
        Err(e) => Err(e),
    }
}

/// Ticket 38: fetch one track by id (`getSong`) — the metadata route for a
/// song that is missing locally (e.g. after a library/folder switch). Falls
/// back to the synced local row when the server is unreachable so deep links
/// still open offline.
#[tauri::command]
pub async fn get_song(
    song_id: String,
    db_state: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    rate_limit: State<'_, RateLimitState>,
) -> AppResult<crate::queries::TrackRow> {
    let auth = auth_state.get()?;
    rate_limit.check(&auth.server_id(), &auth.username)?;
    match client.get_song(&auth, &song_id).await {
        Ok(song) => Ok(crate::commands::search::map_remote_song(&song)),
        Err(err) => match crate::queries::get_track_by_id(song_id, db_state.inner()).await? {
            Some(track) => Ok(track),
            None => Err(err),
        },
    }
}

/// Response for `get_music_folders`: the server's libraries plus the
/// persisted selection (`selectedId: null` = all libraries, the Subsonic
/// default).
#[derive(serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct MusicFoldersResponse {
    pub folders: Vec<crate::subsonic_client::MusicFolder>,
    pub selected_id: Option<i32>,
}

/// Ticket 38: list the server's music folders and the current selection.
/// The server call itself is not folder-scoped (it lists all folders).
#[tauri::command]
pub async fn get_music_folders(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<MusicFoldersResponse> {
    let auth = auth_state.get()?;
    let folders = client.get_music_folders(&auth).await?;
    Ok(MusicFoldersResponse {
        folders,
        selected_id: read_music_folder(&db),
    })
}

/// Ticket 38: select a library (`id: null` = all libraries). Persisting the
/// selection invalidates derived state so the next sync re-derives it under
/// the new scope: `last_sync_ts` (full resync instead of a delta) and
/// `discover_picks` (shelf cached from the old scope's albums).
#[tauri::command]
pub async fn set_music_folder(db: State<'_, DbState>, id: Option<i32>) -> AppResult<()> {
    let sid = db.active_server_id()?;
    let conn = db
        .conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    set_music_folder_inner(&conn, &sid, id)
}

pub(crate) fn set_music_folder_inner(
    conn: &rusqlite::Connection,
    server_id: &str,
    id: Option<i32>,
) -> AppResult<()> {
    match id {
        Some(v) => conn.execute(
            "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'music_folder_id', ?2)
             ON CONFLICT(server_id, key) DO UPDATE SET value = excluded.value",
            rusqlite::params![server_id, v.to_string()],
        )?,
        None => conn.execute(
            "DELETE FROM sync_state WHERE server_id = ?1 AND key = 'music_folder_id'",
            [server_id],
        )?,
    };
    conn.execute(
        "DELETE FROM sync_state
         WHERE server_id = ?1 AND key IN ('last_sync_ts', 'discover_picks')",
        [server_id],
    )?;
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::{set_music_folder_inner, MusicFoldersResponse};
    use crate::error::AppError;
    use crate::rate_limit::RateLimitState;
    use crate::subsonic_client::{AuthConfig, SyncApiClient};

    struct PingMockClient {
        should_fail: bool,
    }

    impl SyncApiClient for PingMockClient {
        async fn ping(&self, _auth: &AuthConfig) -> crate::error::AppResult<()> {
            if self.should_fail {
                Err(AppError::Authentication("bad credentials".into()))
            } else {
                Ok(())
            }
        }
        async fn get_artists(
            &self,
            _auth: &AuthConfig,
            _music_folder_id: Option<i32>,
        ) -> crate::error::AppResult<Vec<crate::subsonic_client::Artist>> {
            Ok(vec![])
        }
        async fn get_album_list(
            &self,
            _auth: &AuthConfig,
            _list_type: &str,
            _o: u32,
            _s: u32,
            _music_folder_id: Option<i32>,
        ) -> crate::error::AppResult<Vec<crate::subsonic_client::Album>> {
            Ok(vec![])
        }
        async fn get_album(
            &self,
            _auth: &AuthConfig,
            _id: &str,
        ) -> crate::error::AppResult<crate::subsonic_client::AlbumDetail> {
            Ok(Default::default())
        }
        async fn get_song(
            &self,
            _auth: &AuthConfig,
            _id: &str,
        ) -> crate::error::AppResult<crate::subsonic_client::AlbumSong> {
            Ok(Default::default())
        }
        async fn get_music_folders(
            &self,
            _auth: &AuthConfig,
        ) -> crate::error::AppResult<Vec<crate::subsonic_client::MusicFolder>> {
            Ok(vec![])
        }
        async fn get_playlists(
            &self,
            _auth: &AuthConfig,
        ) -> crate::error::AppResult<Vec<crate::subsonic_client::Playlist>> {
            Ok(vec![])
        }
        async fn get_playlist(
            &self,
            _auth: &AuthConfig,
            _id: &str,
        ) -> crate::error::AppResult<Vec<crate::subsonic_client::AlbumSong>> {
            Ok(vec![])
        }
        async fn get_scan_status(
            &self,
            _auth: &AuthConfig,
        ) -> crate::error::AppResult<crate::subsonic_client::ScanStatus> {
            Ok(crate::subsonic_client::ScanStatus {
                scanning: false,
                count: None,
            })
        }
        async fn get_indexes(
            &self,
            _auth: &AuthConfig,
            _since: Option<i64>,
            _music_folder_id: Option<i32>,
        ) -> crate::error::AppResult<crate::subsonic_client::Indexes> {
            Ok(Default::default())
        }
        async fn get_music_directory(
            &self,
            _auth: &AuthConfig,
            _id: &str,
        ) -> crate::error::AppResult<crate::subsonic_client::Directory> {
            Ok(Default::default())
        }
        async fn get_starred2(
            &self,
            _auth: &AuthConfig,
        ) -> crate::error::AppResult<crate::subsonic_client::Starred2> {
            Ok(Default::default())
        }
    }

    fn test_auth() -> AuthConfig {
        AuthConfig {
            server_url: "http://localhost:4533".into(),
            username: "test".into(),
            token: "abc".into(),
            salt: "def".into(),
        }
    }

    #[tokio::test]
    async fn ping_success_records_success() {
        let rl = RateLimitState::new();
        rl.record_failure("srv-a", "alice");
        rl.record_failure("srv-a", "alice");
        let client = PingMockClient { should_fail: false };
        let auth = test_auth();

        // Simulate ping_server logic
        let result = client.ping(&auth).await;
        match result {
            Ok(()) => rl.record_success(&auth.server_id(), &auth.username),
            Err(AppError::Authentication(_)) => {
                rl.record_failure(&auth.server_id(), &auth.username)
            }
            Err(_) => {}
        }

        assert!(rl.check(&auth.server_id(), &auth.username).is_ok());
        assert_eq!(
            rl.failure_count(&auth.server_id(), &auth.username).unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn ping_auth_failure_records_failure() {
        let rl = RateLimitState::new();
        let client = PingMockClient { should_fail: true };
        let auth = test_auth();

        // Simulate ping_server logic
        let result = client.ping(&auth).await;
        match result {
            Ok(()) => rl.record_success(&auth.server_id(), &auth.username),
            Err(AppError::Authentication(_)) => {
                rl.record_failure(&auth.server_id(), &auth.username)
            }
            Err(_) => {}
        }

        assert_eq!(
            rl.failure_count(&auth.server_id(), &auth.username).unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn three_auth_failures_triggers_lockout() {
        let rl = RateLimitState::new();
        let client = PingMockClient { should_fail: true };
        let auth = test_auth();

        for _ in 0..3 {
            let result = client.ping(&auth).await;
            match result {
                Ok(()) => rl.record_success(&auth.server_id(), &auth.username),
                Err(AppError::Authentication(_)) => {
                    rl.record_failure(&auth.server_id(), &auth.username)
                }
                Err(_) => {}
            }
        }

        assert!(rl.check(&auth.server_id(), &auth.username).is_err());
        // A different server key is unaffected (ticket 09 isolation).
        assert!(rl.check("srv-other", &auth.username).is_ok());
    }

    /// The registry path the UI's Cancel button exercises: a cancel requested
    /// through `start_sync { cancel: true }` — i.e. `request_active_cancel()`
    /// from *another* invocation — stops a delta that claimed the slot, and
    /// the slot is released once the run ends.
    // The registry lock is deliberately held across the await: serialising the
    // whole run is the point (the registry is a process-wide global).
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn cancel_request_from_another_invocation_stops_the_running_delta() {
        use crate::sync_engine::{request_active_cancel, SYNC_CANCELLED};
        let _lock = crate::test_helpers::shared::ACTIVE_SYNC_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let conn = crate::test_helpers::shared::in_memory_db();
        // Baseline, so the run takes the delta path instead of bootstrapping
        // into a full sync (a different code path than the one under test).
        // The far-future `last_full_sync_ts` keeps slice 10's staleness
        // guard from delegating this run to a full sync for the same reason.
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'last_sync_ts', '1700000000')",
                rusqlite::params![crate::test_helpers::shared::test_server_id()],
            )
            .unwrap();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'last_full_sync_ts', '4102444800')",
                rusqlite::params![crate::test_helpers::shared::test_server_id()],
            )
            .unwrap();

        let mock = crate::test_helpers::sync_mocks::SyncMockApi::empty();
        let auth = test_auth();
        let saw_registration = std::sync::atomic::AtomicBool::new(false);

        // "The user pressed Cancel" the moment the first progress event lands.
        let result = super::delta_sync_cancellable(&mock, &auth, &conn, &|_event| {
            if !saw_registration.swap(true, std::sync::atomic::Ordering::SeqCst) {
                assert!(
                    request_active_cancel(),
                    "the run must have registered in the active-sync slot"
                );
            }
        })
        .await;

        let err = result.expect_err("a cancelled run must not report success");
        assert!(
            err.to_string().contains(SYNC_CANCELLED),
            "expected the cancellation payload, got: {err}"
        );
        assert!(
            !request_active_cancel(),
            "the slot must be released when the run ends"
        );
    }

    /// A cancel invocation with nothing running is a no-op, not an error —
    /// the UI must be able to fire it speculatively.
    #[test]
    fn cancel_without_a_running_sync_reports_nothing_to_cancel() {
        use crate::sync_engine::request_active_cancel;
        let _lock = crate::test_helpers::shared::ACTIVE_SYNC_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        assert!(!super::cancel_active_sync());
        assert!(!request_active_cancel());
    }

    // --- ticket 38: music folder selection ---------------------------------

    #[test]
    fn set_music_folder_persists_and_invalidates_derived_state() {
        let conn = crate::db::in_memory_db();
        conn.execute_batch(
            "INSERT INTO sync_state (server_id, key, value) VALUES
                 ('srv-a', 'last_sync_ts', '1700000000'),
                 ('srv-a', 'discover_picks', '[\"al-1\"]'),
                 ('srv-a', 'music_folder_id', '2')",
        )
        .unwrap();
        set_music_folder_inner(&conn, "srv-a", Some(5)).unwrap();
        let (folder, ts_rows, pick_rows): (Option<String>, i64, i64) = conn
            .query_row(
                "SELECT (SELECT value FROM sync_state WHERE server_id='srv-a' AND key='music_folder_id'),
                        (SELECT COUNT(*) FROM sync_state WHERE server_id='srv-a' AND key='last_sync_ts'),
                        (SELECT COUNT(*) FROM sync_state WHERE server_id='srv-a' AND key='discover_picks')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(folder.as_deref(), Some("5"));
        assert_eq!(ts_rows, 0, "last_sync_ts must be invalidated");
        assert_eq!(pick_rows, 0, "discover_picks must be invalidated");
    }

    #[test]
    fn set_music_folder_none_clears_selection() {
        let conn = crate::db::in_memory_db();
        conn.execute(
            "INSERT INTO sync_state (server_id, key, value) VALUES ('srv-a', 'music_folder_id', '5')",
            [],
        )
        .unwrap();
        set_music_folder_inner(&conn, "srv-a", None).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM sync_state WHERE server_id='srv-a' AND key='music_folder_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(count, 0);
        // Other servers' selections are untouched (rows are server-scoped).
        conn.execute(
            "INSERT INTO sync_state (server_id, key, value) VALUES ('srv-b', 'music_folder_id', '9')",
            [],
        )
        .unwrap();
        set_music_folder_inner(&conn, "srv-a", None).unwrap();
        let other: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_state WHERE server_id='srv-b' AND key='music_folder_id'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(other.as_deref(), Some("9"));
    }

    #[test]
    fn music_folders_response_serializes_camel_case() {
        let resp = MusicFoldersResponse {
            folders: vec![crate::subsonic_client::MusicFolder {
                id: 1,
                name: "Music".into(),
            }],
            selected_id: Some(1),
        };
        let v = serde_json::to_value(&resp).unwrap();
        assert_eq!(v["selectedId"], 1);
        assert_eq!(v["folders"][0]["id"], 1);
        assert_eq!(v["folders"][0]["name"], "Music");
        // No selection → null (all libraries).
        let v2 = serde_json::to_value(MusicFoldersResponse {
            folders: vec![],
            selected_id: None,
        })
        .unwrap();
        assert!(v2["selectedId"].is_null());
        assert!(v2["folders"].as_array().unwrap().is_empty());
    }
}
