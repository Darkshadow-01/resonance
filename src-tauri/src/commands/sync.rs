use crate::auth::AuthState;
use crate::commands::rate_limit::RateLimitState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{AuthConfig, SubsonicClient, SyncApiClient};
use crate::sync_engine::{DeltaSyncResult, SyncEngine};
use tauri::{AppHandle, Emitter, State};

#[tauri::command]
pub async fn update_auth(
    auth_state: State<'_, AuthState>,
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
    auth_state.set(auth)
}

#[tauri::command]
pub async fn run_delta_sync(
    db: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
) -> AppResult<DeltaSyncResult> {
    let auth = auth_state.get()?;
    let engine = SyncEngine::new(&*client, &auth);

    let result = engine
        .delta_sync(&db.conn, &|msg| {
            tracing::info!(target: "sync", "{}", msg);
        })
        .await?;

    Ok(result)
}

#[tauri::command]
pub async fn start_sync(
    db_state: State<'_, DbState>,
    auth_state: State<'_, AuthState>,
    client: State<'_, SubsonicClient>,
    app_handle: AppHandle,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let engine = SyncEngine::new(&*client, &auth);

    let conn = &db_state.conn;
    engine
        .sync_all(conn, &|msg| {
            app_handle.emit("sync-progress", msg).unwrap_or_default();
        })
        .await
}

/// Ping a Subsonic server to verify connectivity and credentials.
/// Delegates to `SyncApiClient::ping`; the webview never handles credential-bearing URLs.
#[tauri::command]
pub async fn ping_server(
    rate_limit: State<'_, RateLimitState>,
    client: State<'_, SubsonicClient>,
    server_url: String,
    username: String,
    token: String,
    salt: String,
) -> AppResult<()> {
    rate_limit.check()?;

    let auth = AuthConfig {
        server_url,
        username,
        token,
        salt,
    };

    match client.ping(&auth).await {
        Ok(()) => {
            rate_limit.record_success();
            Ok(())
        }
        Err(e @ crate::error::AppError::Authentication(_)) => {
            rate_limit.record_failure();
            Err(e)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use crate::commands::rate_limit::RateLimitState;
    use crate::error::AppError;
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
        ) -> crate::error::AppResult<Vec<crate::subsonic_client::Artist>> {
            Ok(vec![])
        }
        async fn get_album_list(
            &self,
            _auth: &AuthConfig,
            _o: u32,
            _s: u32,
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
        ) -> crate::error::AppResult<crate::subsonic_client::Indexes> {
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
        rl.record_failure();
        rl.record_failure();
        let client = PingMockClient { should_fail: false };
        let auth = test_auth();

        // Simulate ping_server logic
        let result = client.ping(&auth).await;
        match result {
            Ok(()) => rl.record_success(),
            Err(AppError::Authentication(_)) => rl.record_failure(),
            Err(_) => {}
        }

        assert!(rl.check().is_ok());
        let state = rl.inner.lock().unwrap();
        assert_eq!(state.0, 0);
    }

    #[tokio::test]
    async fn ping_auth_failure_records_failure() {
        let rl = RateLimitState::new();
        let client = PingMockClient { should_fail: true };
        let auth = test_auth();

        // Simulate ping_server logic
        let result = client.ping(&auth).await;
        match result {
            Ok(()) => rl.record_success(),
            Err(AppError::Authentication(_)) => rl.record_failure(),
            Err(_) => {}
        }

        let state = rl.inner.lock().unwrap();
        assert_eq!(state.0, 1);
    }

    #[tokio::test]
    async fn three_auth_failures_triggers_lockout() {
        let rl = RateLimitState::new();
        let client = PingMockClient { should_fail: true };
        let auth = test_auth();

        for _ in 0..3 {
            let result = client.ping(&auth).await;
            match result {
                Ok(()) => rl.record_success(),
                Err(AppError::Authentication(_)) => rl.record_failure(),
                Err(_) => {}
            }
        }

        assert!(rl.check().is_err());
    }
}
