use crate::commands::sync::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{AuthConfig, StarApiClient};
use rusqlite::Connection;
use std::sync::Mutex;
use tauri::State;

/// Maps entity type to the allowed table name, or None if invalid.
/// Prevents SQL injection by rejecting unknown types before any `format!()`.
fn star_table_name(entity_type: &str) -> Option<&'static str> {
    match entity_type {
        "track" => Some("tracks"),
        "album" => Some("albums"),
        "artist" => Some("artists"),
        _ => None,
    }
}

pub async fn star_entity(
    id: String,
    entity_type: String,
    star: bool,
    auth: &AuthConfig,
    client: &impl StarApiClient,
    conn: &Mutex<Connection>,
) -> AppResult<()> {
    let table = match star_table_name(&entity_type) {
        Some(t) => t,
        None => return Ok(()),
    };

    if star {
        client.star(auth, &id).await?;
    } else {
        client.unstar(auth, &id).await?;
    }

    let conn = conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    if star {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            .to_string();
        conn.execute(
            &format!("UPDATE {} SET starred = ?1 WHERE id = ?2", table),
            rusqlite::params![now, id],
        )?;
    } else {
        conn.execute(
            &format!("UPDATE {} SET starred = NULL WHERE id = ?1", table),
            rusqlite::params![id],
        )?;
    }
    Ok(())
}

#[tauri::command]
pub async fn star_entity_cmd(
    id: String,
    entity_type: String,
    star: bool,
    auth_state: State<'_, AuthState>,
    db_state: State<'_, DbState>,
    client: State<'_, crate::subsonic_client::SubsonicClient>,
) -> AppResult<()> {
    let auth = auth_state.get()?;
    star_entity(id, entity_type, star, &auth, &*client, &db_state.conn).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::db;
    use crate::test_helpers::shared::test_auth;
    use crate::test_helpers::star_mocks::StarMockApi;

    fn test_db() -> Mutex<Connection> {
        Mutex::new(db::in_memory_db())
    }

    #[tokio::test]
    async fn star_track_sets_starred() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO tracks (id, title, duration) VALUES ('tr-1', 'Song', 180)",
                [],
            )
            .unwrap();
        let auth = test_auth();
        let client = StarMockApi;
        star_entity("tr-1".into(), "track".into(), true, &auth, &client, &conn)
            .await
            .unwrap();
        let starred: Option<String> = conn
            .lock()
            .unwrap()
            .query_row("SELECT starred FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(starred.is_some());
    }

    #[tokio::test]
    async fn unstar_track_clears_starred() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO tracks (id, title, starred, duration) VALUES ('tr-1', 'Song', '2024-01-01', 180)",
                [],
            )
            .unwrap();
        let auth = test_auth();
        let client = StarMockApi;
        star_entity("tr-1".into(), "track".into(), false, &auth, &client, &conn)
            .await
            .unwrap();
        let starred: Option<String> = conn
            .lock()
            .unwrap()
            .query_row("SELECT starred FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(starred.is_none());
    }

    #[tokio::test]
    async fn star_album_sets_starred() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO artists (id, name) VALUES ('ar-1', 'Artist')",
                [],
            )
            .unwrap();
        conn.lock()
            .unwrap()
            .execute("INSERT INTO albums (id, name, artist, artist_id) VALUES ('al-1', 'Album', 'Artist', 'ar-1')", [])
            .unwrap();
        let auth = test_auth();
        let client = StarMockApi;
        star_entity("al-1".into(), "album".into(), true, &auth, &client, &conn)
            .await
            .unwrap();
        let starred: Option<String> = conn
            .lock()
            .unwrap()
            .query_row("SELECT starred FROM albums WHERE id = 'al-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(starred.is_some());
    }

    #[tokio::test]
    async fn star_artist_sets_starred() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute(
                "INSERT INTO artists (id, name) VALUES ('ar-1', 'Artist')",
                [],
            )
            .unwrap();
        let auth = test_auth();
        let client = StarMockApi;
        star_entity("ar-1".into(), "artist".into(), true, &auth, &client, &conn)
            .await
            .unwrap();
        let starred: Option<String> = conn
            .lock()
            .unwrap()
            .query_row("SELECT starred FROM artists WHERE id = 'ar-1'", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(starred.is_some());
    }

    #[tokio::test]
    async fn unknown_entity_type_is_noop() {
        let conn = test_db();
        let auth = test_auth();
        let client = StarMockApi;
        star_entity("x-1".into(), "playlist".into(), true, &auth, &client, &conn)
            .await
            .unwrap();
    }

    #[test]
    fn star_table_name_valid_types() {
        assert_eq!(star_table_name("track"), Some("tracks"));
        assert_eq!(star_table_name("album"), Some("albums"));
        assert_eq!(star_table_name("artist"), Some("artists"));
    }

    #[test]
    fn star_table_name_unknown_returns_none() {
        assert_eq!(star_table_name("playlist"), None);
        assert_eq!(star_table_name(""), None);
        assert_eq!(star_table_name("tracks"), None);
        assert_eq!(star_table_name("DROP TABLE songs"), None);
    }
}
