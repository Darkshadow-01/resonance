#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod sync_mocks {
    use crate::error::AppResult;
    use crate::subsonic_client::*;
    use async_trait::async_trait;
    use std::collections::HashMap;

    pub struct SyncMockApi {
        pub artists: Vec<Artist>,
        pub albums: Vec<Album>,
        pub album_details: HashMap<String, AlbumDetail>,
        pub playlists: Vec<Playlist>,
        pub playlist_entries: HashMap<String, Vec<AlbumSong>>,
        pub scanning: bool,
        pub indexes: Indexes,
    }

    impl SyncMockApi {
        pub fn empty() -> Self {
            Self {
                artists: vec![],
                albums: vec![],
                album_details: HashMap::new(),
                playlists: vec![],
                playlist_entries: HashMap::new(),
                scanning: false,
                indexes: Indexes::default(),
            }
        }
    }

    #[async_trait]
    impl SyncApiClient for SyncMockApi {
        async fn get_artists(&self, _auth: &AuthConfig) -> AppResult<Vec<Artist>> {
            Ok(self.artists.clone())
        }
        async fn get_album_list(
            &self,
            _auth: &AuthConfig,
            _offset: u32,
            _size: u32,
        ) -> AppResult<Vec<Album>> {
            Ok(self.albums.clone())
        }
        async fn get_album(&self, _auth: &AuthConfig, album_id: &str) -> AppResult<AlbumDetail> {
            Ok(self
                .album_details
                .get(album_id)
                .cloned()
                .unwrap_or_default())
        }
        async fn get_playlists(&self, _auth: &AuthConfig) -> AppResult<Vec<Playlist>> {
            Ok(self.playlists.clone())
        }
        async fn get_playlist(&self, _auth: &AuthConfig, pid: &str) -> AppResult<Vec<AlbumSong>> {
            Ok(self.playlist_entries.get(pid).cloned().unwrap_or_default())
        }
        async fn get_scan_status(&self, _auth: &AuthConfig) -> AppResult<ScanStatus> {
            Ok(ScanStatus {
                scanning: self.scanning,
                count: None,
            })
        }
        async fn get_indexes(
            &self,
            _auth: &AuthConfig,
            _if_modified_since: Option<i64>,
        ) -> AppResult<Indexes> {
            Ok(self.indexes.clone())
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod star_mocks {
    use crate::error::AppResult;
    use crate::subsonic_client::*;
    use async_trait::async_trait;

    pub struct StarMockApi;

    #[async_trait]
    impl StarApiClient for StarMockApi {
        async fn star(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
            Ok(())
        }
        async fn unstar(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
            Ok(())
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod shared {
    use crate::db;
    use crate::subsonic_client::AuthConfig;
    use rusqlite::Connection;
    use std::sync::Mutex;

    pub fn test_auth() -> AuthConfig {
        AuthConfig {
            server_url: "http://localhost:4533".into(),
            username: "test".into(),
            token: "abc".into(),
            salt: "def".into(),
        }
    }

    pub fn in_memory_db() -> Mutex<Connection> {
        Mutex::new(db::in_memory_db())
    }
}
