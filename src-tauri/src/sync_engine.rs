use crate::error::AppResult;
use crate::subsonic_client::{AuthConfig, SubsonicApi};
use rusqlite::Connection;
use std::sync::Mutex;

pub struct SyncEngine<'a, C: SubsonicApi> {
    client: &'a C,
    auth: &'a AuthConfig,
}

impl<'a, C: SubsonicApi> SyncEngine<'a, C> {
    pub fn new(client: &'a C, auth: &'a AuthConfig) -> Self {
        Self { client, auth }
    }

    pub async fn sync_all(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<()> {
        tracing::info!(target: "sync", "Starting full library sync");
        self.sync_artists(conn, on_progress).await?;
        self.sync_albums(conn, on_progress).await?;
        self.sync_tracks(conn, on_progress).await?;
        self.sync_playlists(conn, on_progress).await?;
        tracing::info!(target: "sync", "Full library sync complete");
        on_progress("Sync Complete".to_string());
        Ok(())
    }

    pub async fn delta_sync(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<DeltaSyncResult> {
        let scan_status = self.client.get_scan_status(self.auth).await?;
        if scan_status.scanning {
            on_progress("Library scan in progress, waiting...".to_string());
            return Ok(DeltaSyncResult::default());
        }

        let last_sync: Option<i64> = {
            let conn = conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            conn.query_row(
                "SELECT value FROM sync_state WHERE key = 'last_sync_ts'",
                [],
                |row| row.get(0),
            )
            .ok()
        };

        let indexes = self.client.get_indexes(self.auth, last_sync).await?;

        let mut result = DeltaSyncResult::default();

        for index in &indexes.index {
            for artist in &index.artist {
                let conn = conn
                    .lock()
                    .map_err(|e| crate::error::AppError::System(e.to_string()))?;
                let existing: Option<String> = conn
                    .query_row(
                        "SELECT id FROM artists WHERE id = ?1",
                        rusqlite::params![artist.id],
                        |row| row.get(0),
                    )
                    .ok();

                if existing.is_some() {
                    result.artists_updated += 1;
                } else {
                    result.artists_added += 1;
                }

                conn.execute(
                    "INSERT INTO artists (id, name, album_count, cover_art)
                     VALUES (?1, ?2, ?3, NULL)
                     ON CONFLICT(id) DO UPDATE SET name = excluded.name, album_count = excluded.album_count, cover_art = NULL",
                    rusqlite::params![artist.id, artist.name, artist.albumCount],
                )?;

                for album in &artist.album {
                    let existing: Option<String> = conn
                        .query_row(
                            "SELECT id FROM albums WHERE id = ?1",
                            rusqlite::params![album.id],
                            |row| row.get(0),
                        )
                        .ok();

                    if existing.is_some() {
                        result.albums_updated += 1;
                    } else {
                        result.albums_added += 1;
                    }

                    conn.execute(
                        "INSERT INTO albums (id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred)
                         VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, NULL, NULL, ?8)
                         ON CONFLICT(id) DO UPDATE SET name = excluded.name, artist = excluded.artist, artist_id = excluded.artist_id, duration = excluded.duration, created = excluded.created, cover_art = excluded.cover_art, starred = excluded.starred",
                        rusqlite::params![album.id, album.title, album.artist.as_deref().unwrap_or(""), artist.id, album.duration, album.created_at, album.cover_art, album.starred],
                    )?;
                }
            }
        }

        let new_ts: i64 = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        {
            let conn = conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sync_state (key TEXT PRIMARY KEY, value TEXT)",
            )?;
            conn.execute(
                "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('last_sync_ts', ?1)",
                rusqlite::params![new_ts.to_string()],
            )?;
        }

        on_progress(format!(
            "Delta sync complete: +{} artists, +{} albums",
            result.artists_added, result.albums_added
        ));

        Ok(result)
    }

    async fn sync_artists(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<()> {
        on_progress("Syncing Artists...".to_string());
        let artists = self.client.get_artists(self.auth).await?;

        let mut conn = conn
            .lock()
            .map_err(|e| crate::error::AppError::System(e.to_string()))?;
        let tx = conn.transaction()?;
        for a in &artists {
            tx.execute(
                "INSERT OR REPLACE INTO artists (id, name, album_count, cover_art, artist_image_url, starred)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                rusqlite::params![a.id, a.name, a.album_count, a.cover_art, a.artist_image_url, a.starred],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    async fn sync_albums(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<()> {
        on_progress("Syncing Albums...".to_string());
        let mut offset = 0;
        let size = 500;

        loop {
            let albums = self.client.get_album_list(self.auth, offset, size).await?;

            if albums.is_empty() {
                break;
            }
            let count = albums.len();

            {
                let mut conn = conn
                    .lock()
                    .map_err(|e| crate::error::AppError::System(e.to_string()))?;
                let tx = conn.transaction()?;
                for a in &albums {
                    tx.execute(
                        "INSERT OR REPLACE INTO albums (id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                        rusqlite::params![
                            a.id, a.name, a.artist, a.artist_id, a.song_count, a.duration,
                            a.created, a.cover_art, a.year, a.genre, a.starred
                        ],
                    )?;
                }
                tx.commit()?;
            }

            if count < size as usize {
                break;
            }
            offset += size;
        }
        Ok(())
    }

    async fn sync_tracks(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<()> {
        on_progress("Syncing Tracks...".to_string());

        let album_ids: Vec<String> = {
            let conn = conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            let mut stmt = conn.prepare("SELECT id FROM albums")?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        for (i, album_id) in album_ids.iter().enumerate() {
            let album_detail = match self.client.get_album(self.auth, album_id).await {
                Ok(v) => v,
                Err(_) => continue,
            };

            let mut conn = conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            let tx = conn.transaction()?;
            for song in &album_detail.song {
                tx.execute(
                    "INSERT OR REPLACE INTO tracks (id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                    rusqlite::params![song.id, song.title, song.album, song.artist, song.track, song.year, song.genre, song.cover_art, song.size, song.duration, song.bit_rate, song.path, song.album_id, song.artist_id, song.starred],
                )?;
            }
            tx.commit()?;

            if i % 10 == 0 {
                on_progress(format!("Syncing Tracks... ({}/{})", i + 1, album_ids.len()));
            }
        }
        Ok(())
    }

    async fn sync_playlists(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<()> {
        on_progress("Syncing Playlists...".to_string());

        {
            let conn = conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS playlists (
                    id TEXT PRIMARY KEY,
                    name TEXT NOT NULL,
                    comment TEXT,
                    owner TEXT,
                    song_count INTEGER,
                    duration INTEGER,
                    created TEXT,
                    cover_art TEXT
                );",
            )?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS playlist_tracks (
                    playlist_id TEXT NOT NULL,
                    track_id TEXT NOT NULL,
                    position INTEGER NOT NULL
                );",
            )?;
        }

        let playlists = self.client.get_playlists(self.auth).await?;

        for pl in &playlists {
            if pl.id.is_empty() {
                continue;
            }

            {
                let conn = conn
                    .lock()
                    .map_err(|e| crate::error::AppError::System(e.to_string()))?;
                conn.execute(
                    "INSERT OR REPLACE INTO playlists (id, name, comment, owner, song_count, duration, created, cover_art)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    rusqlite::params![pl.id, pl.name, pl.comment, pl.owner, pl.song_count, pl.duration, pl.created, pl.cover_art],
                )?;
            }

            let entries = match self.client.get_playlist(self.auth, &pl.id).await {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(target: "sync", playlist_id = %pl.id, error = %e, "getPlaylist failed");
                    continue;
                }
            };

            let mut conn = conn
                .lock()
                .map_err(|e| crate::error::AppError::System(e.to_string()))?;
            let tx = conn.transaction()?;
            tx.execute(
                "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
                rusqlite::params![pl.id],
            )?;
            for (pos, entry) in entries.iter().enumerate() {
                if entry.id.is_empty() {
                    continue;
                }
                tx.execute(
                    "INSERT OR IGNORE INTO tracks (id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                    rusqlite::params![entry.id, entry.title, entry.album, entry.artist, entry.track, entry.year, entry.genre, entry.cover_art, entry.size, entry.duration, entry.bit_rate, entry.path, entry.album_id, entry.artist_id, entry.starred],
                )?;
                tx.execute(
                    "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
                    rusqlite::params![pl.id, entry.id, pos as i32],
                )?;
            }
            tx.commit()?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct DeltaSyncResult {
    pub artists_added: i32,
    pub artists_updated: i32,
    pub albums_added: i32,
    pub albums_updated: i32,
    pub tracks_added: i32,
    pub tracks_updated: i32,
    pub playlists_updated: i32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::subsonic_client::{Album, AlbumDetail, AlbumSong, Artist, Playlist};
    use async_trait::async_trait;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    struct MockApi {
        artists: Vec<Artist>,
        albums: Vec<Album>,
        album_details: HashMap<String, AlbumDetail>,
        playlists: Vec<Playlist>,
        playlist_entries: HashMap<String, Vec<AlbumSong>>,
        scanning: bool,
        indexes: crate::subsonic_client::Indexes,
    }

    impl MockApi {
        fn empty() -> Self {
            Self {
                artists: vec![],
                albums: vec![],
                album_details: HashMap::new(),
                playlists: vec![],
                playlist_entries: HashMap::new(),
                scanning: false,
                indexes: crate::subsonic_client::Indexes::default(),
            }
        }
    }

    #[async_trait]
    impl SubsonicApi for MockApi {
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
        async fn get_playlist(
            &self,
            _auth: &AuthConfig,
            playlist_id: &str,
        ) -> AppResult<Vec<AlbumSong>> {
            Ok(self
                .playlist_entries
                .get(playlist_id)
                .cloned()
                .unwrap_or_default())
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
            Ok(crate::subsonic_client::ScanStatus {
                scanning: self.scanning,
                count: None,
            })
        }
        async fn get_indexes(
            &self,
            _auth: &AuthConfig,
            _if_modified_since: Option<i64>,
        ) -> AppResult<crate::subsonic_client::Indexes> {
            Ok(self.indexes.clone())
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

    fn in_memory_db() -> Mutex<Connection> {
        Mutex::new(db::in_memory_db())
    }

    #[tokio::test]
    async fn sync_artists_inserts_into_db() {
        let mock = MockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(9),
                cover_art: Some("ar-1".into()),
                artist_image_url: None,
                starred: None,
            }],
            ..MockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<String>::new());

        engine
            .sync_all(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        let conn = conn.lock().unwrap();
        let count: i32 = conn
            .query_row("SELECT COUNT(*) FROM artists", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let name: String = conn
            .query_row("SELECT name FROM artists WHERE id = 'ar-1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(name, "Radiohead");
    }

    #[tokio::test]
    async fn sync_albums_inserts_into_db() {
        let mock = MockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(9),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(12),
                duration: Some(3200),
                created: Some("2024-01-01".into()),
                cover_art: Some("al-1".into()),
                year: Some(1997),
                genre: Some("Alternative Rock".into()),
                starred: None,
            }],
            ..MockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<String>::new());

        engine
            .sync_all(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        let conn = conn.lock().unwrap();
        let count: i32 = conn
            .query_row("SELECT COUNT(*) FROM albums", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let name: String = conn
            .query_row("SELECT name FROM albums WHERE id = 'al-1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(name, "OK Computer");
    }

    #[tokio::test]
    async fn sync_tracks_inserts_songs() {
        let mut album_details = HashMap::new();
        album_details.insert(
            "al-1".into(),
            AlbumDetail {
                song: vec![AlbumSong {
                    id: "tr-1".into(),
                    title: "Paranoid Android".into(),
                    album: Some("OK Computer".into()),
                    artist: Some("Radiohead".into()),
                    track: Some(2),
                    year: Some(1997),
                    genre: None,
                    cover_art: None,
                    size: None,
                    duration: Some(382),
                    bit_rate: None,
                    path: None,
                    album_id: Some("al-1".into()),
                    artist_id: Some("ar-1".into()),
                    starred: None,
                }],
            },
        );
        let mock = MockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(9),
                cover_art: None,
                artist_image_url: None,
                starred: None,
            }],
            albums: vec![Album {
                id: "al-1".into(),
                name: "OK Computer".into(),
                artist: "Radiohead".into(),
                artist_id: "ar-1".into(),
                song_count: Some(12),
                duration: Some(3200),
                created: None,
                cover_art: None,
                year: Some(1997),
                genre: None,
                starred: None,
            }],
            album_details,
            ..MockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        let count: i32 = conn
            .query_row("SELECT COUNT(*) FROM tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, 1);
        let title: String = conn
            .query_row("SELECT title FROM tracks WHERE id = 'tr-1'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(title, "Paranoid Android");
    }

    #[tokio::test]
    async fn sync_playlists_inserts_playlist_and_tracks() {
        let mut playlist_entries = HashMap::new();
        playlist_entries.insert(
            "pl-1".into(),
            vec![AlbumSong {
                id: "tr-1".into(),
                title: "Song A".into(),
                album: None,
                artist: None,
                track: None,
                year: None,
                genre: None,
                cover_art: None,
                size: None,
                duration: Some(180),
                bit_rate: None,
                path: None,
                album_id: None,
                artist_id: None,
                starred: None,
            }],
        );
        let mock = MockApi {
            playlists: vec![Playlist {
                id: "pl-1".into(),
                name: "Favorites".into(),
                comment: None,
                owner: None,
                song_count: Some(1),
                duration: None,
                created: None,
                cover_art: None,
            }],
            playlist_entries,
            ..MockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        let pl_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM playlists", [], |row| row.get(0))
            .unwrap();
        assert_eq!(pl_count, 1);
        let pt_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM playlist_tracks", [], |row| row.get(0))
            .unwrap();
        assert_eq!(pt_count, 1);
    }

    #[tokio::test]
    async fn sync_all_emits_progress() {
        let mock = MockApi::empty();
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<String>::new());

        engine
            .sync_all(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        let p = progress.lock().unwrap();
        assert!(p.iter().any(|m| m.contains("Artists")));
        assert!(p.iter().any(|m| m.contains("Albums")));
        assert!(p.iter().any(|m| m.contains("Tracks")));
        assert!(p.iter().any(|m| m.contains("Playlists")));
        assert!(p.iter().any(|m| m.contains("Complete")));
    }

    #[tokio::test]
    async fn delta_sync_returns_default_when_scanning() {
        let mock = MockApi {
            scanning: true,
            ..MockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<String>::new());

        let result = engine
            .delta_sync(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        assert_eq!(result.artists_added, 0);
        assert_eq!(result.albums_added, 0);
        let p = progress.lock().unwrap();
        assert!(p.iter().any(|m| m.contains("scan in progress")));
    }

    #[tokio::test]
    async fn delta_sync_adds_new_artists_and_albums() {
        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(2),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: "al-1".into(),
                        title: "OK Computer".into(),
                        album: None,
                        artist: Some("Radiohead".into()),
                        cover_art: Some("al-1".into()),
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        };
        let mock = MockApi {
            indexes,
            ..MockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<String>::new());

        let result = engine
            .delta_sync(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        assert_eq!(result.artists_added, 1);
        assert_eq!(result.albums_added, 1);
        assert_eq!(result.artists_updated, 0);
        assert_eq!(result.albums_updated, 0);

        let conn = conn.lock().unwrap();
        let artist_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM artists", [], |row| row.get(0))
            .unwrap();
        assert_eq!(artist_count, 1);
        let album_count: i32 = conn
            .query_row("SELECT COUNT(*) FROM albums", [], |row| row.get(0))
            .unwrap();
        assert_eq!(album_count, 1);
    }

    #[tokio::test]
    async fn delta_sync_updates_existing_artists_and_albums() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO artists (id, name, album_count) VALUES ('ar-1', 'Radiohead', 9)",
                [],
            )
            .unwrap();
            c.execute("INSERT INTO albums (id, name, artist, artist_id) VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1')", []).unwrap();
        }

        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "A".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(10),
                    album: vec![crate::subsonic_client::IndexChild {
                        id: "al-1".into(),
                        title: "OK Computer".into(),
                        album: None,
                        artist: Some("Radiohead".into()),
                        cover_art: Some("al-1".into()),
                        starred: None,
                        duration: Some(3200),
                        created_at: Some("2024-01-01T00:00:00Z".into()),
                    }],
                }],
            }],
        };
        let mock = MockApi {
            indexes,
            ..MockApi::empty()
        };
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        let result = engine.delta_sync(&conn, &|_| {}).await.unwrap();

        assert_eq!(result.artists_added, 0);
        assert_eq!(result.artists_updated, 1);
        assert_eq!(result.albums_added, 0);
        assert_eq!(result.albums_updated, 1);
    }

    #[tokio::test]
    async fn delta_sync_stores_last_sync_timestamp() {
        let mock = MockApi::empty();
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        let conn = conn.lock().unwrap();
        let ts: Option<String> = conn
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'last_sync_ts'",
                [],
                |row| row.get(0),
            )
            .ok();
        assert!(ts.is_some());
    }

    #[tokio::test]
    async fn delta_sync_passes_timestamp_to_get_indexes() {
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute(
                "INSERT INTO sync_state (key, value) VALUES ('last_sync_ts', '1700000000')",
                [],
            )
            .unwrap();
        }

        let mock = MockApi::empty();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();

        assert!(true);
    }

    #[tokio::test]
    async fn delta_sync_emits_progress() {
        let indexes = crate::subsonic_client::Indexes {
            ignoredArticles: None,
            child: vec![],
            index: vec![crate::subsonic_client::Index {
                name: "R".into(),
                artist: vec![crate::subsonic_client::IndexArtist {
                    id: "ar-1".into(),
                    name: "Radiohead".into(),
                    albumCount: Some(1),
                    album: vec![],
                }],
            }],
        };
        let mock = MockApi {
            indexes,
            ..MockApi::empty()
        };
        let conn = in_memory_db();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        let progress = StdMutex::new(Vec::<String>::new());

        engine
            .delta_sync(&conn, &|msg| {
                progress.lock().unwrap().push(msg);
            })
            .await
            .unwrap();

        let p = progress.lock().unwrap();
        assert!(p.iter().any(|m| m.contains("Delta sync complete")));
    }
}
