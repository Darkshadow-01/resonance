use crate::commands::sync::AuthState;
use crate::db::DbState;
use crate::error::AppResult;
use crate::subsonic_client::{chrono_now, AuthConfig, SubsonicApi};
use rusqlite::Connection;
use std::sync::Mutex;
use tauri::State;

pub async fn star_entity(
    id: String,
    entity_type: String,
    star: bool,
    auth: &AuthConfig,
    client: &impl SubsonicApi,
    conn: &Mutex<Connection>,
) -> AppResult<()> {
    if star {
        client.star(auth, &id).await?;
    } else {
        client.unstar(auth, &id).await?;
    }

    let table = match entity_type.as_str() {
        "track" => "tracks",
        "album" => "albums",
        "artist" => "artists",
        _ => return Ok(()),
    };

    let conn = conn
        .lock()
        .map_err(|e| crate::error::AppError::System(e.to_string()))?;
    if star {
        let now = chrono_now();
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
) -> AppResult<()> {
    let auth = auth_state.get()?;
    let client = crate::subsonic_client::SubsonicClient::new();
    star_entity(id, entity_type, star, &auth, &client, &db_state.conn).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subsonic_client::{Album, Artist};
    use async_trait::async_trait;

    struct MockApi;

    #[async_trait]
    impl SubsonicApi for MockApi {
        async fn get_artists(&self, _auth: &AuthConfig) -> AppResult<Vec<Artist>> {
            Ok(vec![])
        }
        async fn get_album_list(
            &self,
            _auth: &AuthConfig,
            _offset: u32,
            _size: u32,
        ) -> AppResult<Vec<Album>> {
            Ok(vec![])
        }
        async fn get_album(
            &self,
            _auth: &AuthConfig,
            _album_id: &str,
        ) -> AppResult<crate::subsonic_client::AlbumDetail> {
            unimplemented!()
        }
        async fn get_playlists(
            &self,
            _auth: &AuthConfig,
        ) -> AppResult<Vec<crate::subsonic_client::Playlist>> {
            Ok(vec![])
        }
        async fn get_playlist(
            &self,
            _auth: &AuthConfig,
            _playlist_id: &str,
        ) -> AppResult<Vec<crate::subsonic_client::AlbumSong>> {
            Ok(vec![])
        }
        async fn star(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
            Ok(())
        }
        async fn unstar(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
            Ok(())
        }
        async fn get_scan_status(
            &self,
            _auth: &AuthConfig,
        ) -> AppResult<crate::subsonic_client::ScanStatus> {
            Ok(crate::subsonic_client::ScanStatus::default())
        }
        async fn get_indexes(
            &self,
            _auth: &AuthConfig,
            _if_modified_since: Option<i64>,
        ) -> AppResult<crate::subsonic_client::Indexes> {
            Ok(crate::subsonic_client::Indexes::default())
        }
    }

    fn test_db() -> Mutex<Connection> {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE artists (id TEXT PRIMARY KEY, name TEXT, starred TEXT);
             CREATE TABLE albums (id TEXT PRIMARY KEY, name TEXT, starred TEXT);
             CREATE TABLE tracks (id TEXT PRIMARY KEY, title TEXT, starred TEXT);",
        )
        .unwrap();
        Mutex::new(conn)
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
    async fn star_track_sets_starred() {
        let conn = test_db();
        conn.lock()
            .unwrap()
            .execute("INSERT INTO tracks (id, title) VALUES ('tr-1', 'Song')", [])
            .unwrap();
        let auth = test_auth();
        let client = MockApi;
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
                "INSERT INTO tracks (id, title, starred) VALUES ('tr-1', 'Song', '2024-01-01')",
                [],
            )
            .unwrap();
        let auth = test_auth();
        let client = MockApi;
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
            .execute("INSERT INTO albums (id, name) VALUES ('al-1', 'Album')", [])
            .unwrap();
        let auth = test_auth();
        let client = MockApi;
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
        let client = MockApi;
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
        let client = MockApi;
        star_entity("x-1".into(), "playlist".into(), true, &auth, &client, &conn)
            .await
            .unwrap();
    }
}
