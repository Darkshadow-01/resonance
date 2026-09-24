use crate::error::{AppError, AppResult};
use crate::subsonic_client::{AuthConfig, SyncApiClient};
use rusqlite::Connection;
use std::sync::Mutex;

fn lock_conn(conn: &Mutex<Connection>) -> AppResult<std::sync::MutexGuard<'_, Connection>> {
    conn.lock().map_err(|e| AppError::System(e.to_string()))
}

pub struct SyncEngine<'a, C: SyncApiClient> {
    client: &'a C,
    auth: &'a AuthConfig,
}

impl<'a, C: SyncApiClient> SyncEngine<'a, C> {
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
        self.sync_starred(conn, on_progress).await?;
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
            let conn = lock_conn(conn)?;
            conn.query_row(
                "SELECT value FROM sync_state WHERE key = 'last_sync_ts'",
                [],
                |row| row.get(0),
            )
            .ok()
        };

        let indexes = self.client.get_indexes(self.auth, last_sync).await?;

        let mut result = DeltaSyncResult::default();

        {
            let mut guard = lock_conn(conn)?;
            let tx = guard.transaction()?;
            {
                let mut artist_stmt = tx.prepare(
                    "INSERT INTO artists (id, name, album_count, cover_art)
                     VALUES (?1, ?2, ?3, NULL)
                     ON CONFLICT(id) DO UPDATE SET name = excluded.name, album_count = excluded.album_count, cover_art = NULL",
                )?;
                let mut album_stmt = tx.prepare(
                    "INSERT INTO albums (id, name, artist, artist_id, song_count, duration, created, cover_art, year, genre, starred)
                     VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, NULL, NULL, ?8)
                     ON CONFLICT(id) DO UPDATE SET name = excluded.name, artist = excluded.artist, artist_id = excluded.artist_id, duration = excluded.duration, created = excluded.created, cover_art = excluded.cover_art, starred = excluded.starred",
                )?;

                for index in &indexes.index {
                    for artist in &index.artist {
                        let existing: Option<String> = tx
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

                        artist_stmt.execute(rusqlite::params![
                            artist.id,
                            artist.name,
                            artist.albumCount
                        ])?;

                        for album in &artist.album {
                            let existing: Option<String> = tx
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

                            album_stmt.execute(rusqlite::params![
                                album.id,
                                album.title,
                                album.artist.as_deref().unwrap_or(""),
                                artist.id,
                                album.duration,
                                album.created_at,
                                album.cover_art,
                                album.starred
                            ])?;
                        }
                    }
                }
            }
            tx.commit()?;
        } // guard dropped here

        let new_ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;

        {
            let conn = lock_conn(conn)?;
            conn.execute(
                "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('last_sync_ts', ?1)",
                rusqlite::params![new_ts.to_string()],
            )?;
            // Invalidate discover picks so next home load reshuffles
            conn.execute("DELETE FROM sync_state WHERE key = 'discover_picks'", [])?;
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

        let mut conn = lock_conn(conn)?;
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
                let mut conn = lock_conn(conn)?;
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
            let conn = lock_conn(conn)?;
            let mut stmt = conn.prepare("SELECT id FROM albums")?;
            let rows = stmt.query_map([], |row| row.get(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };

        let total = album_ids.len();

        // Fetch all album details first (HTTP, no lock held)
        let mut all_songs: Vec<Vec<crate::subsonic_client::AlbumSong>> = Vec::new();
        for (i, album_id) in album_ids.iter().enumerate() {
            let album_detail = match self.client.get_album(self.auth, album_id).await {
                Ok(v) => v,
                Err(_) => continue,
            };
            all_songs.push(album_detail.song);

            if i % 10 == 0 {
                on_progress(format!("Syncing Tracks... ({}/{})", i + 1, total));
            }
        }

        // Single lock + single transaction for all DB writes
        let mut conn = lock_conn(conn)?;
        let tx = conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT OR REPLACE INTO tracks (id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            )?;

            for songs in &all_songs {
                for song in songs {
                    let rg = song.replay_gain.as_ref();
                    stmt.execute(rusqlite::params![
                        song.id,
                        song.title,
                        song.album,
                        song.artist,
                        song.track,
                        song.year,
                        song.genre,
                        song.cover_art,
                        song.size,
                        song.duration,
                        song.bit_rate,
                        song.path,
                        song.album_id,
                        song.artist_id,
                        song.starred,
                        rg.and_then(|g| g.track_gain),
                        rg.and_then(|g| g.album_gain),
                        rg.and_then(|g| g.track_peak),
                        rg.and_then(|g| g.album_peak)
                    ])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    async fn sync_playlists(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<()> {
        on_progress("Syncing Playlists...".to_string());

        let playlists = self.client.get_playlists(self.auth).await?;

        // Fetch all playlist entries first (HTTP, no lock held)
        let mut playlist_data: Vec<(
            usize,
            &crate::subsonic_client::Playlist,
            Vec<crate::subsonic_client::AlbumSong>,
        )> = Vec::new();
        for (i, pl) in playlists.iter().enumerate() {
            if pl.id.is_empty() {
                continue;
            }
            let entries = match self.client.get_playlist(self.auth, &pl.id).await {
                Ok(v) => v,
                Err(e) => {
                    tracing::warn!(target: "sync", playlist_id = %pl.id, error = %e, "getPlaylist failed");
                    continue;
                }
            };
            playlist_data.push((i, pl, entries));
        }

        // Single lock acquisition for all DB operations
        let mut conn = lock_conn(conn)?;
        let tx = conn.transaction()?;
        {
            let mut playlist_stmt = tx.prepare(
                "INSERT OR REPLACE INTO playlists (id, name, comment, owner, song_count, duration, created, cover_art)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            let mut delete_tracks_stmt =
                tx.prepare("DELETE FROM playlist_tracks WHERE playlist_id = ?1")?;
            let mut insert_track_stmt = tx.prepare(
                "INSERT OR IGNORE INTO tracks (id, title, album, artist, track, year, genre, cover_art, size, duration, bit_rate, path, album_id, artist_id, starred, track_gain, album_gain, track_peak, album_peak)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19)",
            )?;
            let mut insert_pl_track_stmt = tx.prepare(
                "INSERT INTO playlist_tracks (playlist_id, track_id, position) VALUES (?1, ?2, ?3)",
            )?;

            for (_i, pl, entries) in &playlist_data {
                playlist_stmt.execute(rusqlite::params![
                    pl.id,
                    pl.name,
                    pl.comment,
                    pl.owner,
                    pl.song_count,
                    pl.duration,
                    pl.created,
                    pl.cover_art
                ])?;

                delete_tracks_stmt.execute(rusqlite::params![pl.id])?;

                for (pos, entry) in entries.iter().enumerate() {
                    if entry.id.is_empty() {
                        continue;
                    }
                    let rg = entry.replay_gain.as_ref();
                    insert_track_stmt.execute(rusqlite::params![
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
                        rg.and_then(|g| g.track_gain),
                        rg.and_then(|g| g.album_gain),
                        rg.and_then(|g| g.track_peak),
                        rg.and_then(|g| g.album_peak)
                    ])?;
                    insert_pl_track_stmt.execute(rusqlite::params![pl.id, entry.id, pos as i32])?;
                }
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Reconcile starred flags from getStarred2 after library sync.
    /// Failure is non-fatal: local stars stay as last known state.
    async fn sync_starred(
        &self,
        conn: &Mutex<Connection>,
        on_progress: &(dyn Fn(String) + Send + Sync),
    ) -> AppResult<()> {
        on_progress("Syncing Favorites...".to_string());
        let starred = match self.client.get_starred2(self.auth).await {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(target: "sync", error = %e, "getStarred2 failed; keeping local starred flags");
                return Ok(());
            }
        };

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs()
            .to_string();

        let mut conn = lock_conn(conn)?;
        let tx = conn.transaction()?;
        // Clear then set: getStarred2 is the source of truth for favorites.
        tx.execute("UPDATE artists SET starred = NULL", [])?;
        tx.execute("UPDATE albums SET starred = NULL", [])?;
        tx.execute("UPDATE tracks SET starred = NULL", [])?;
        for a in &starred.artist {
            let ts = a.starred.clone().unwrap_or_else(|| now.clone());
            tx.execute(
                "UPDATE artists SET starred = ?1 WHERE id = ?2",
                rusqlite::params![ts, a.id],
            )?;
        }
        for a in &starred.album {
            let ts = a.starred.clone().unwrap_or_else(|| now.clone());
            tx.execute(
                "UPDATE albums SET starred = ?1 WHERE id = ?2",
                rusqlite::params![ts, a.id],
            )?;
        }
        for s in &starred.song {
            let ts = s.starred.clone().unwrap_or_else(|| now.clone());
            tx.execute(
                "UPDATE tracks SET starred = ?1 WHERE id = ?2",
                rusqlite::params![ts, s.id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct DeltaSyncResult {
    pub artists_added: i32,
    pub artists_updated: i32,
    pub albums_added: i32,
    pub albums_updated: i32,
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::subsonic_client::{Album, AlbumDetail, AlbumSong, Artist, Playlist};
    use crate::test_helpers::shared::{in_memory_db, test_auth};
    use crate::test_helpers::sync_mocks::SyncMockApi;
    use std::collections::HashMap;
    use std::sync::Mutex as StdMutex;

    #[tokio::test]
    async fn sync_artists_inserts_into_db() {
        let mock = SyncMockApi {
            artists: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: Some(9),
                cover_art: Some("ar-1".into()),
                artist_image_url: None,
                starred: None,
            }],
            ..SyncMockApi::empty()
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
        let mock = SyncMockApi {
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
            ..SyncMockApi::empty()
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
                    replay_gain: None,
                }],
            },
        );
        let mock = SyncMockApi {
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
            ..SyncMockApi::empty()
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
                replay_gain: None,
            }],
        );
        let mock = SyncMockApi {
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
            ..SyncMockApi::empty()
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
        let mock = SyncMockApi::empty();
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
        assert!(p.iter().any(|m| m.contains("Favorites")));
        assert!(p.iter().any(|m| m.contains("Complete")));
    }

    #[tokio::test]
    async fn sync_starred_reconciles_starred_flags() {
        use crate::subsonic_client::Starred2;
        let starred = Starred2 {
            artist: vec![Artist {
                id: "ar-1".into(),
                name: "Radiohead".into(),
                album_count: None,
                cover_art: None,
                artist_image_url: None,
                starred: Some("2024-06-01T00:00:00Z".into()),
            }],
            album: vec![],
            song: vec![AlbumSong {
                id: "tr-1".into(),
                title: "Karma Police".into(),
                album: Some("OK Computer".into()),
                artist: Some("Radiohead".into()),
                track: Some(6),
                year: None,
                genre: None,
                cover_art: None,
                size: None,
                duration: Some(200),
                bit_rate: None,
                path: None,
                album_id: None,
                artist_id: None,
                starred: Some("2024-06-02T00:00:00Z".into()),
                replay_gain: None,
            }],
        };
        let mock = SyncMockApi {
            starred2: starred,
            ..SyncMockApi::empty()
        };
        let conn = in_memory_db();
        {
            let c = conn.lock().unwrap();
            c.execute_batch(
                "INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-1', 'Radiohead');
                 INSERT OR IGNORE INTO artists (id, name) VALUES ('ar-2', 'Björk');
                 INSERT OR IGNORE INTO albums (id, name, artist, artist_id) VALUES ('al-1', 'OK Computer', 'Radiohead', 'ar-1');
                 INSERT OR IGNORE INTO tracks (id, title, duration) VALUES ('tr-1', 'Karma Police', 200);
                 INSERT OR IGNORE INTO tracks (id, title, duration) VALUES ('tr-2', 'Let Down', 200);
                 UPDATE artists SET starred = 'stale' WHERE id = 'ar-2';
                 UPDATE tracks SET starred = 'stale' WHERE id = 'tr-2';",
            )
            .unwrap();
        }
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);
        engine.sync_all(&conn, &|_| {}).await.unwrap();

        let c = conn.lock().unwrap();
        let ar1: Option<String> = c
            .query_row("SELECT starred FROM artists WHERE id = 'ar-1'", [], |r| {
                r.get(0)
            })
            .ok();
        let ar2: Option<String> = c
            .query_row("SELECT starred FROM artists WHERE id = 'ar-2'", [], |r| {
                r.get(0)
            })
            .ok();
        let tr1: Option<String> = c
            .query_row("SELECT starred FROM tracks WHERE id = 'tr-1'", [], |r| {
                r.get(0)
            })
            .ok();
        let tr2: Option<String> = c
            .query_row("SELECT starred FROM tracks WHERE id = 'tr-2'", [], |r| {
                r.get(0)
            })
            .ok();
        assert_eq!(ar1.as_deref(), Some("2024-06-01T00:00:00Z"));
        assert_eq!(ar2, None, "unstarred artist cleared");
        assert_eq!(tr1.as_deref(), Some("2024-06-02T00:00:00Z"));
        assert_eq!(tr2, None, "unstarred track cleared");
    }

    #[tokio::test]
    async fn delta_sync_returns_default_when_scanning() {
        let mock = SyncMockApi {
            scanning: true,
            ..SyncMockApi::empty()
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
        let mock = SyncMockApi {
            indexes,
            ..SyncMockApi::empty()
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
        let mock = SyncMockApi {
            indexes,
            ..SyncMockApi::empty()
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
        let mock = SyncMockApi::empty();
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

        let mock = SyncMockApi::empty();
        let auth = test_auth();
        let engine = SyncEngine::new(&mock, &auth);

        engine.delta_sync(&conn, &|_| {}).await.unwrap();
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
        let mock = SyncMockApi {
            indexes,
            ..SyncMockApi::empty()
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
