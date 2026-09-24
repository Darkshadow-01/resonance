#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod sync_mocks {
    use crate::error::AppResult;
    use crate::subsonic_client::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    pub struct SyncMockApi {
        pub artists: Vec<Artist>,
        pub albums: Vec<Album>,
        pub album_details: HashMap<String, AlbumDetail>,
        pub playlists: Vec<Playlist>,
        pub playlist_entries: HashMap<String, Vec<AlbumSong>>,
        pub scanning: bool,
        pub indexes: Indexes,
        pub starred2: Starred2,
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
                starred2: Starred2::default(),
            }
        }
    }

    impl SyncApiClient for SyncMockApi {
        async fn ping(&self, _auth: &AuthConfig) -> AppResult<()> {
            Ok(())
        }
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
        async fn get_starred2(&self, _auth: &AuthConfig) -> AppResult<Starred2> {
            Ok(self.starred2.clone())
        }
    }

    impl PlaylistApiClient for PlaylistMockApi {
        async fn create_playlist(&self, _auth: &AuthConfig, name: &str) -> AppResult<Playlist> {
            self.created.lock().unwrap().push(name.to_string());
            Ok(Playlist {
                id: format!("pl-{}", self.created.lock().unwrap().len()),
                name: name.to_string(),
                comment: None,
                owner: Some("test".into()),
                song_count: Some(0),
                duration: None,
                created: None,
                cover_art: None,
            })
        }
        async fn rename_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
            name: &str,
        ) -> AppResult<()> {
            self.renamed
                .lock()
                .unwrap()
                .push((playlist_id.to_string(), name.to_string()));
            Ok(())
        }
        async fn delete_playlist(&self, _auth: &AuthConfig, playlist_id: &str) -> AppResult<()> {
            self.deleted.lock().unwrap().push(playlist_id.to_string());
            Ok(())
        }
        async fn add_track_to_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
            track_id: &str,
        ) -> AppResult<()> {
            self.added
                .lock()
                .unwrap()
                .push((playlist_id.to_string(), track_id.to_string()));
            Ok(())
        }
        async fn remove_track_from_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
            index: u32,
        ) -> AppResult<()> {
            self.removed
                .lock()
                .unwrap()
                .push((playlist_id.to_string(), index));
            Ok(())
        }
    }

    pub struct PlaylistMockApi {
        pub created: Mutex<Vec<String>>,
        pub renamed: Mutex<Vec<(String, String)>>,
        pub deleted: Mutex<Vec<String>>,
        pub added: Mutex<Vec<(String, String)>>,
        pub removed: Mutex<Vec<(String, u32)>>,
    }

    impl Default for PlaylistMockApi {
        fn default() -> Self {
            Self::new()
        }
    }

    impl PlaylistMockApi {
        pub fn new() -> Self {
            Self {
                created: Mutex::new(Vec::new()),
                renamed: Mutex::new(Vec::new()),
                deleted: Mutex::new(Vec::new()),
                added: Mutex::new(Vec::new()),
                removed: Mutex::new(Vec::new()),
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod star_mocks {
    use crate::error::AppResult;
    use crate::subsonic_client::*;

    pub struct StarMockApi;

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
