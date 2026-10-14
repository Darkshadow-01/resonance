use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use crate::subsonic_client::{AuthConfig, RatingApiClient, Remote};
use rusqlite::Connection;
use std::sync::Mutex;
use tauri::State;

/// Maps entity type to the allowed table name, or Err if invalid. Rejects
/// unknown types before any SQL (no silent no-op — the frontend only sends
/// known types, so a miss is a contract bug worth surfacing). Accepts both
/// the command vocabulary (`track`/`album`) and the offline outbox
/// vocabulary (`rating_song`/`rating_album`).
pub fn rating_table_name(entity_type: &str) -> AppResult<&'static str> {
    match entity_type {
        "track" | "rating_song" => Ok("tracks"),
        "album" | "rating_album" => Ok("albums"),
        _ => Err(AppError::System(format!(
            "unknown rating entity_type: {entity_type}"
        ))),
    }
}

/// Range-check a rating (`0..=5`, `0` = clear). Shared by the online
/// command and the outbox payload parser so both reject with one message.
pub fn checked_rating(rating: i32) -> AppResult<i32> {
    if (0..=5).contains(&rating) {
        Ok(rating)
    } else {
        Err(AppError::System(format!(
            "rating must be 0..=5, got {rating}"
        )))
    }
}

/// Result of a `setRating` attempt. `source` is `"server"` (applied and
/// written back locally) or `"unsupported"` (server lacks the endpoint —
/// nothing was written locally; the caller must not fake the write).
/// `rating` echoes the applied value (`0..=5`, `0` = cleared) or `null`.
#[derive(serde::Serialize, Debug, Clone, PartialEq, Eq)]
pub struct RatingOutcome {
    pub source: &'static str,
    pub rating: Option<i32>,
}

/// Server-first `setRating` with local write-back. Rating must be `0..=5`
/// where `0` clears. On `Remote::Unsupported` NO local write happens.
/// Network errors propagate as `Err` so the frontend can enqueue the outbox
/// mutation instead.
pub async fn set_rating_inner(
    id: String,
    entity_type: String,
    rating: i32,
    auth: &AuthConfig,
    client: &impl RatingApiClient,
    conn: &Mutex<Connection>,
) -> AppResult<RatingOutcome> {
    let rating = checked_rating(rating)?;
    let table = rating_table_name(&entity_type)?;
    match client.set_rating(auth, &id, rating).await? {
        Remote::Server(()) => {
            let conn = conn.lock().map_err(|e| AppError::System(e.to_string()))?;
            apply_local_rating(&conn, &auth.server_id(), table, &id, rating)?;
            Ok(RatingOutcome {
                source: "server",
                rating: Some(rating),
            })
        }
        // The server never accepted the rating — a local write here would
        // show a star the server doesn't have (and sync would keep it via
        // COALESCE, masking the gap).
        Remote::Unsupported => Ok(RatingOutcome {
            source: "unsupported",
            rating: None,
        }),
    }
}

/// Apply a rating to the local library row only (no server call). `0`
/// clears (`NULL`), matching Subsonic semantics. Shared by the online path
/// (after server confirm) and the offline outbox enqueue.
pub fn apply_local_rating(
    conn: &Connection,
    server_id: &str,
    table: &str,
    id: &str,
    rating: i32,
) -> AppResult<()> {
    let value = if rating == 0 { None } else { Some(rating) };
    conn.execute(
        &format!(
            "UPDATE {} SET rating = ?1 WHERE server_id = ?2 AND id = ?3",
            table
        ),
        rusqlite::params![value, server_id, id],
    )?;
    Ok(())
}

#[tauri::command]
pub async fn set_rating(
    id: String,
    entity_type: String,
    rating: i32,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, crate::subsonic_client::SubsonicClient>,
) -> AppResult<RatingOutcome> {
    let auth = auth_state.get()?;
    set_rating_inner(id, entity_type, rating, &auth, &*client, &db_state.conn).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;
    use crate::test_helpers::shared::test_auth;

    fn test_db() -> Mutex<Connection> {
        Mutex::new(db::in_memory_db())
    }

    /// Rows must live under the test auth's server id for scoped updates.
    fn sid() -> String {
        test_auth().server_id()
    }

    /// Configurable mock: `unsupported` flips the Remote outcome, `fail`
    /// simulates a transport error (for the outbox contract).
    struct RatingMock {
        unsupported: bool,
        fail: bool,
        calls: Mutex<Vec<(String, i32)>>,
    }

    impl RatingMock {
        fn ok() -> Self {
            Self {
                unsupported: false,
                fail: false,
                calls: Mutex::new(Vec::new()),
            }
        }

        fn unsupported() -> Self {
            Self {
                unsupported: true,
                fail: false,
                calls: Mutex::new(Vec::new()),
            }
        }
    }

    impl RatingApiClient for RatingMock {
        async fn set_rating(
            &self,
            _auth: &AuthConfig,
            id: &str,
            rating: i32,
        ) -> AppResult<Remote<()>> {
            if self.fail {
                return Err(AppError::Network("Connection failed".into()));
            }
            self.calls.lock().unwrap().push((id.to_string(), rating));
            if self.unsupported {
                Ok(Remote::Unsupported)
            } else {
                Ok(Remote::Server(()))
            }
        }
    }

    #[tokio::test]
    async fn rate_track_sets_local_rating() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO tracks (server_id, id, title, duration) VALUES (?1, 'tr-1', 'Song', 180)",
                [sid()],
            )
            .unwrap();
        let auth = test_auth();
        let client = RatingMock::ok();
        let out = set_rating_inner("tr-1".into(), "track".into(), 4, &auth, &client, &conn)
            .await
            .unwrap();
        assert_eq!(
            out,
            RatingOutcome {
                source: "server",
                rating: Some(4)
            }
        );
        let rating: Option<i32> = conn
            .lock()
            .unwrap()
            .query_row("SELECT rating FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rating, Some(4));
        assert_eq!(client.calls.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn rate_album_sets_local_rating() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO artists (server_id, id, name) VALUES (?1, 'ar-1', 'Artist')",
                [sid()],
            )
            .unwrap();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO albums (server_id, id, name, artist, artist_id) VALUES (?1, 'al-1', 'Album', 'Artist', 'ar-1')",
                [sid()],
            )
            .unwrap();
        let auth = test_auth();
        let client = RatingMock::ok();
        let out = set_rating_inner("al-1".into(), "album".into(), 5, &auth, &client, &conn)
            .await
            .unwrap();
        assert_eq!(out.source, "server");
        let rating: Option<i32> = conn
            .lock()
            .unwrap()
            .query_row("SELECT rating FROM albums WHERE id = 'al-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rating, Some(5));
    }

    #[tokio::test]
    async fn rating_zero_clears_local_rating() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO tracks (server_id, id, title, duration, rating) VALUES (?1, 'tr-1', 'Song', 180, 3)",
                [sid()],
            )
            .unwrap();
        let auth = test_auth();
        let client = RatingMock::ok();
        let out = set_rating_inner("tr-1".into(), "track".into(), 0, &auth, &client, &conn)
            .await
            .unwrap();
        // Echoes the requested value (0 = cleared), not NULL.
        assert_eq!(out.rating, Some(0));
        let rating: Option<i32> = conn
            .lock()
            .unwrap()
            .query_row("SELECT rating FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rating, None);
    }

    #[tokio::test]
    async fn out_of_range_rating_is_rejected_before_server_call() {
        let conn = test_db();
        let auth = test_auth();
        let client = RatingMock::ok();
        for bad in [6, -1, 99] {
            let err = set_rating_inner("tr-1".into(), "track".into(), bad, &auth, &client, &conn)
                .await
                .unwrap_err();
            assert!(
                err.to_string().contains("0..=5"),
                "rating {bad} accepted: {err}"
            );
        }
        assert!(client.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn unknown_entity_type_is_rejected_not_noop() {
        let conn = test_db();
        let auth = test_auth();
        let client = RatingMock::ok();
        let err = set_rating_inner("x-1".into(), "playlist".into(), 3, &auth, &client, &conn)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("unknown rating entity_type"));
        assert!(client.calls.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn unsupported_server_writes_nothing_locally() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO tracks (server_id, id, title, duration, rating) VALUES (?1, 'tr-1', 'Song', 180, 2)",
                [sid()],
            )
            .unwrap();
        let auth = test_auth();
        let client = RatingMock::unsupported();
        let out = set_rating_inner("tr-1".into(), "track".into(), 5, &auth, &client, &conn)
            .await
            .unwrap();
        assert_eq!(
            out,
            RatingOutcome {
                source: "unsupported",
                rating: None
            }
        );
        let rating: Option<i32> = conn
            .lock()
            .unwrap()
            .query_row("SELECT rating FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(rating, Some(2), "local rating must stay untouched");
    }

    #[tokio::test]
    async fn network_failure_propagates_for_outbox_enqueue() {
        let conn = test_db();
        let auth = test_auth();
        let mut client = RatingMock::ok();
        client.fail = true;
        let err = set_rating_inner("tr-1".into(), "track".into(), 3, &auth, &client, &conn)
            .await
            .unwrap_err();
        match err {
            AppError::Network(_) => {}
            other => panic!("expected Network error, got {other:?}"),
        }
    }

    #[test]
    fn rating_table_name_valid_types() {
        assert_eq!(rating_table_name("track").unwrap(), "tracks");
        assert_eq!(rating_table_name("album").unwrap(), "albums");
        assert_eq!(rating_table_name("rating_song").unwrap(), "tracks");
        assert_eq!(rating_table_name("rating_album").unwrap(), "albums");
    }

    #[test]
    fn rating_table_name_unknown_is_err() {
        assert!(rating_table_name("artist").is_err());
        assert!(rating_table_name("playlist").is_err());
        assert!(rating_table_name("").is_err());
        assert!(rating_table_name("DROP TABLE tracks").is_err());
    }
}
