//! Offline desktop verification at the core boundary: synced catalog reads,
//! cached cover art, durable outbox/scrobble replay, conflict policy, and
//! reconnect delta reconciliation.
//!
//! Every test is hermetic: SQLite in memory or a temp file, loopback HTTP
//! only for the cover cache, and mock API clients elsewhere.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Mutex;

use resonance_core::cover_cache::CoverCache;
use resonance_core::db::{init_db_at, DbState};
use resonance_core::error::{AppError, AppResult};
use resonance_core::listening_history::{enqueue_scrobble, flush_scrobbles};
use resonance_core::outbox::{enqueue_mutation_inner, flush_inner, FlushReport};
use resonance_core::queries;
use resonance_core::subsonic_client::{
    Album, AlbumDetail, AlbumSong, Artist, AuthConfig, Index, IndexArtist, IndexChild, Indexes,
    Playlist, PlaylistApiClient, RatingApiClient, Remote, ScrobbleApiClient, StarApiClient,
};
use resonance_core::sync_engine::SyncEngine;
use resonance_core::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
use resonance_core::test_helpers::sync_mocks::SyncMockApi;

fn auth(server_url: &str) -> AuthConfig {
    AuthConfig {
        server_url: server_url.into(),
        username: "tester".into(),
        token: "token".into(),
        salt: "salt".into(),
    }
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("resonance-offline-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn db_at(name: &str) -> DbState {
    let dir = temp_dir(name);
    init_db_at(dir.join("resonance.sqlite")).expect("database")
}

fn sample_song(id: &str, title: &str, album_id: &str) -> AlbumSong {
    AlbumSong {
        id: id.into(),
        title: title.into(),
        album: Some("Blue in Green".into()),
        artist: Some("Blue Note".into()),
        track: Some(1),
        year: Some(1959),
        genre: Some("Jazz".into()),
        cover_art: Some("al-1".into()),
        duration: Some(337),
        album_id: Some(album_id.into()),
        artist_id: Some("ar-1".into()),
        ..Default::default()
    }
}

/// One artist, one album, one track.
fn one_album_mock() -> SyncMockApi {
    let mut mock = SyncMockApi::empty();
    mock.artists = vec![Artist {
        id: "ar-1".into(),
        name: "Blue Note".into(),
        album_count: Some(1),
        cover_art: Some("ar-1".into()),
        artist_image_url: None,
        starred: None,
    }];
    mock.albums = vec![Album {
        id: "al-1".into(),
        name: "Blue in Green".into(),
        artist: "Blue Note".into(),
        artist_id: "ar-1".into(),
        song_count: Some(2),
        duration: Some(674),
        created: Some("2024-01-01T00:00:00Z".into()),
        cover_art: Some("al-1".into()),
        year: Some(1959),
        genre: Some("Jazz".into()),
        starred: None,
        user_rating: None,
    }];
    mock.album_details.insert(
        "al-1".into(),
        AlbumDetail {
            id: Some("al-1".into()),
            name: Some("Blue in Green".into()),
            artist: Some("Blue Note".into()),
            artist_id: Some("ar-1".into()),
            song_count: Some(2),
            duration: Some(674),
            year: Some(1959),
            genre: Some("Jazz".into()),
            cover_art: Some("al-1".into()),
            song: vec![
                sample_song("tr-1", "Blue in Green", "al-1"),
                sample_song("tr-2", "So What", "al-1"),
            ],
            ..Default::default()
        },
    );
    mock
}

// ---------------------------------------------------------------------------
// 1. Synced catalog browse/search with no server calls
// ---------------------------------------------------------------------------

#[tokio::test]
async fn offline_catalog_browse_and_search_need_no_network() {
    let db = db_at("catalog");
    let auth = auth("http://mock.local");
    db.set_active_server_id(auth.server_id()).expect("scope");
    let mock = one_album_mock();
    SyncEngine::new(&mock, &auth)
        .sync_all(&db.conn, &|_| {})
        .await
        .expect("sync");

    // Every read below is local-only: it takes DbState, never a network client.
    let artists = queries::get_all_artists(None, None, None, None, &db)
        .await
        .expect("artists");
    assert_eq!(artists.len(), 1);
    assert_eq!(artists[0].name, "Blue Note");

    let albums = queries::get_all_albums(None, None, None, None, &db)
        .await
        .expect("albums");
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].name, "Blue in Green");

    let tracks = queries::get_tracks_by_album("al-1".into(), &db)
        .await
        .expect("album tracks");
    assert_eq!(tracks.len(), 2);
    assert_eq!(tracks[0].title, "Blue in Green");

    let by_id = queries::get_track_by_id("tr-2".into(), &db)
        .await
        .expect("track by id")
        .expect("track present");
    assert_eq!(by_id.title, "So What");

    let search = queries::search_local("Blue".into(), None, None, None, &db).expect("search");
    assert_eq!(search.albums.len(), 1);
    assert_eq!(search.albums[0].id, "al-1");
    assert!(!search.tracks.is_empty(), "local FTS finds synced tracks");
}

// ---------------------------------------------------------------------------
// 2. Cached cover art is served with the network gone
// ---------------------------------------------------------------------------

#[tokio::test]
async fn cached_cover_art_survives_offline() {
    let dir = temp_dir("covers");
    let body = b"\x89PNG\r\n\x1a\ncached-cover-bytes".to_vec();
    let server = DownloadServer::start(DownloadBehavior {
        body: body.clone(),
        ..DownloadBehavior::default()
    });

    let cache = CoverCache::new(dir.clone());
    let online_auth = auth(&server.base_url());
    let fetched = cache
        .get_or_fetch(&online_auth, "al-1", "300")
        .await
        .expect("initial fetch");
    assert_eq!(fetched, body);
    assert!(server.hit_count() >= 1);

    // Fresh cache process over the same directory, pointed at a dead endpoint:
    // the local read wins before any network attempt.
    let offline_cache = CoverCache::new(dir.clone());
    let offline_auth = auth("http://127.0.0.1:1");
    let cached = offline_cache
        .get_or_fetch(&offline_auth, "al-1", "300")
        .await
        .expect("cached cover offline");
    assert_eq!(cached, body);

    let _ = std::fs::remove_dir_all(dir);
}

// ---------------------------------------------------------------------------
// 3. Outbox + scrobble queue: offline enqueue, reconnect replay, no dups
// ---------------------------------------------------------------------------

struct OfflineMockApi {
    online: AtomicBool,
    renames: Mutex<Vec<(String, String)>>,
    adds: Mutex<Vec<(String, String)>>,
    stars: AtomicU32,
    ratings: Mutex<Vec<(String, i32)>>,
    scrobbles: Mutex<Vec<(String, i64, bool)>>,
    server_playlist_ids: Mutex<HashMap<String, Vec<String>>>,
}

impl OfflineMockApi {
    fn new() -> Self {
        Self {
            online: AtomicBool::new(false),
            renames: Mutex::new(Vec::new()),
            adds: Mutex::new(Vec::new()),
            stars: AtomicU32::new(0),
            ratings: Mutex::new(Vec::new()),
            scrobbles: Mutex::new(Vec::new()),
            server_playlist_ids: Mutex::new(HashMap::new()),
        }
    }

    fn is_online(&self) -> bool {
        self.online.load(Ordering::SeqCst)
    }
}

impl PlaylistApiClient for OfflineMockApi {
    async fn create_playlist(&self, _auth: &AuthConfig, _name: &str) -> AppResult<Playlist> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        Ok(Playlist {
            id: "pl-new".into(),
            name: "New".into(),
            comment: None,
            owner: None,
            song_count: Some(0),
            duration: Some(0),
            created: None,
            cover_art: None,
            readonly: None,
            valid_until: None,
        })
    }
    async fn rename_playlist(
        &self,
        _auth: &AuthConfig,
        playlist_id: &str,
        name: &str,
    ) -> AppResult<()> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        self.renames
            .lock()
            .unwrap()
            .push((playlist_id.into(), name.into()));
        Ok(())
    }
    async fn delete_playlist(&self, _auth: &AuthConfig, _playlist_id: &str) -> AppResult<()> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        Ok(())
    }
    async fn add_track_to_playlist(
        &self,
        _auth: &AuthConfig,
        playlist_id: &str,
        track_id: &str,
    ) -> AppResult<()> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        self.adds
            .lock()
            .unwrap()
            .push((playlist_id.into(), track_id.into()));
        Ok(())
    }
    async fn remove_track_from_playlist(
        &self,
        _auth: &AuthConfig,
        _playlist_id: &str,
        _index: u32,
    ) -> AppResult<()> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        Ok(())
    }
    async fn reorder_playlist(
        &self,
        _auth: &AuthConfig,
        _playlist_id: &str,
        _current_count: u32,
        _track_ids: &[String],
    ) -> AppResult<()> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        Ok(())
    }
}

impl StarApiClient for OfflineMockApi {
    async fn star(&self, _auth: &AuthConfig, _id: &str) -> AppResult<()> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        self.stars.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
    async fn unstar(&self, auth: &AuthConfig, id: &str) -> AppResult<()> {
        self.star(auth, id).await
    }
}

impl RatingApiClient for OfflineMockApi {
    async fn set_rating(&self, _auth: &AuthConfig, id: &str, rating: i32) -> AppResult<Remote<()>> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        self.ratings.lock().unwrap().push((id.into(), rating));
        Ok(Remote::Server(()))
    }
}

impl resonance_core::outbox::OutboxApiClient for OfflineMockApi {
    async fn playlist_track_ids(
        &self,
        _auth: &AuthConfig,
        playlist_id: &str,
    ) -> AppResult<Vec<String>> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        Ok(self
            .server_playlist_ids
            .lock()
            .unwrap()
            .get(playlist_id)
            .cloned()
            .unwrap_or_default())
    }
}

impl ScrobbleApiClient for OfflineMockApi {
    async fn scrobble(
        &self,
        _auth: &AuthConfig,
        id: &str,
        time_ms: i64,
        submission: bool,
    ) -> AppResult<()> {
        if !self.is_online() {
            return Err(AppError::Network("Connection failed".into()));
        }
        self.scrobbles
            .lock()
            .unwrap()
            .push((id.into(), time_ms, submission));
        Ok(())
    }
}

fn outbox_rows(conn: &Mutex<rusqlite::Connection>) -> i64 {
    conn.lock()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM offline_mutations", [], |r| r.get(0))
        .unwrap()
}

#[tokio::test]
async fn offline_mutations_and_scrobble_queue_replay_once_on_reconnect() {
    let db = Mutex::new(resonance_core::in_memory_db());
    let api = OfflineMockApi::new();
    let auth = auth("http://mock.local");
    let sid = auth.server_id();
    {
        let conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO artists (server_id, id, name) VALUES (?1, 'ar-1', 'Artist')",
            [&sid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlists (server_id, id, name) VALUES (?1, 'pl-1', 'Old')",
            [&sid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO tracks (server_id, id, title, duration, album_id, artist_id)
             VALUES (?1, 'tr-1', 'Song', 180, NULL, NULL)",
            [&sid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO playlist_tracks (server_id, playlist_id, track_id, position)
             VALUES (?1, 'pl-1', 't1', 0), (?1, 'pl-1', 't2', 1)",
            [&sid],
        )
        .unwrap();
    }
    api.server_playlist_ids
        .lock()
        .unwrap()
        .insert("pl-1".into(), vec!["t1".into(), "t2".into()]);

    // Offline: all writes apply locally and land in the durable outboxes.
    {
        let mut conn = db.lock().unwrap();
        enqueue_mutation_inner(&mut conn, &sid, "star_song", "tr-1", "star", "{}").unwrap();
        enqueue_mutation_inner(
            &mut conn,
            &sid,
            "rating_song",
            "tr-1",
            "set",
            r#"{"rating":4}"#,
        )
        .unwrap();
        enqueue_mutation_inner(
            &mut conn,
            &sid,
            "playlist_update",
            "pl-1",
            "rename",
            r#"{"name":"New","baseTrackIds":["t1","t2"]}"#,
        )
        .unwrap();
        enqueue_mutation_inner(
            &mut conn,
            &sid,
            "playlist_add_tracks",
            "pl-1",
            "add",
            r#"{"trackIds":["t3"],"baseTrackIds":["t1","t2"]}"#,
        )
        .unwrap();
    }
    assert_eq!(outbox_rows(&db), 4);

    // Scrobble enabled while offline: the shell's offline path enqueues only
    // (`queue_scrobble`), leaving the row due for the reconnect flush.
    enqueue_scrobble(&db.lock().unwrap(), &sid, "tr-1", 1234).unwrap();
    let queued: i64 = db
        .lock()
        .unwrap()
        .query_row("SELECT COUNT(*) FROM scrobble_queue", [], |r| r.get(0))
        .unwrap();
    assert_eq!(queued, 1);
    assert!(api.renames.lock().unwrap().is_empty());
    assert_eq!(api.stars.load(Ordering::SeqCst), 0);
    assert!(api.scrobbles.lock().unwrap().is_empty());

    // Reconnect: replay outbox and scrobbles exactly once.
    api.online.store(true, Ordering::SeqCst);
    let report: FlushReport = flush_inner(&db, &api, &auth).await.unwrap();
    assert_eq!(report.flushed, 4);
    assert_eq!(report.failed, 0);
    assert_eq!(report.dropped, 0);
    assert_eq!(outbox_rows(&db), 0);
    assert_eq!(api.stars.load(Ordering::SeqCst), 1);
    assert_eq!(
        api.ratings.lock().unwrap().as_slice(),
        &[("tr-1".to_string(), 4)]
    );
    assert_eq!(
        api.renames.lock().unwrap().as_slice(),
        &[("pl-1".to_string(), "New".to_string())]
    );
    assert_eq!(
        api.adds.lock().unwrap().as_slice(),
        &[("pl-1".to_string(), "t3".to_string())]
    );

    let flushed = flush_scrobbles(&db, &api, &auth).await.unwrap();
    assert_eq!(flushed, 1);
    assert_eq!(
        api.scrobbles.lock().unwrap().as_slice(),
        &[("tr-1".to_string(), 1234, true)]
    );

    // A second reconnect pass sends nothing again — no duplicates.
    let second = flush_inner(&db, &api, &auth).await.unwrap();
    assert_eq!(second.flushed, 0);
    assert_eq!(api.stars.load(Ordering::SeqCst), 1);
    assert_eq!(api.renames.lock().unwrap().len(), 1);
    assert_eq!(api.adds.lock().unwrap().len(), 1);
    assert_eq!(flush_scrobbles(&db, &api, &auth).await.unwrap(), 0);
    assert_eq!(api.scrobbles.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn conflicting_playlist_edit_is_discarded_under_conflict_policy() {
    let db = Mutex::new(resonance_core::in_memory_db());
    let api = OfflineMockApi::new();
    api.online.store(true, Ordering::SeqCst);
    let auth = auth("http://mock.local");
    let sid = auth.server_id();
    {
        let mut conn = db.lock().unwrap();
        conn.execute(
            "INSERT INTO playlists (server_id, id, name) VALUES (?1, 'pl-1', 'Old')",
            [&sid],
        )
        .unwrap();
        enqueue_mutation_inner(
            &mut conn,
            &sid,
            "playlist_update",
            "pl-1",
            "rename",
            r#"{"name":"Mine","baseTrackIds":["t1","t2"]}"#,
        )
        .unwrap();
    }
    // Another client changed the playlist while we were offline.
    api.server_playlist_ids
        .lock()
        .unwrap()
        .insert("pl-1".into(), vec!["t9".into(), "t1".into(), "t2".into()]);

    let report = flush_inner(&db, &api, &auth).await.unwrap();
    assert_eq!(report.flushed, 0);
    assert_eq!(report.conflicts, vec!["pl-1".to_string()]);
    assert!(api.renames.lock().unwrap().is_empty());
    assert_eq!(outbox_rows(&db), 0);
}

// ---------------------------------------------------------------------------
// 4. Reconnect delta sync reconciles the synced catalog
// ---------------------------------------------------------------------------

#[tokio::test]
async fn reconnect_delta_sync_reconciles_synced_catalog() {
    let db = db_at("delta");
    let auth = auth("http://mock.local");
    let sid = auth.server_id();
    db.set_active_server_id(sid.clone()).expect("scope");

    // Baseline from a previous full sync: delta path, fresh full-sync marker.
    {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'last_sync_ts', '1700000000')",
            [&sid],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO sync_state (server_id, key, value) VALUES (?1, 'last_full_sync_ts', '4102444800')",
            [&sid],
        )
        .unwrap();
    }

    let mut mock = SyncMockApi::empty();
    mock.indexes = Indexes {
        ignoredArticles: None,
        child: vec![],
        index: vec![Index {
            name: "B".into(),
            artist: vec![IndexArtist {
                id: "ar-1".into(),
                name: "Blue Note".into(),
                albumCount: Some(1),
                album: vec![IndexChild {
                    id: "al-1".into(),
                    title: "Blue in Green".into(),
                    album: None,
                    artist: Some("Blue Note".into()),
                    cover_art: Some("al-1".into()),
                    starred: None,
                    duration: Some(674),
                    created_at: Some("2024-01-01T00:00:00Z".into()),
                }],
            }],
        }],
    };
    mock.album_details.insert(
        "al-1".into(),
        AlbumDetail {
            id: Some("al-1".into()),
            name: Some("Blue in Green".into()),
            artist: Some("Blue Note".into()),
            artist_id: Some("ar-1".into()),
            song_count: Some(1),
            duration: Some(337),
            cover_art: Some("al-1".into()),
            song: vec![sample_song("tr-1", "Blue in Green", "al-1")],
            ..Default::default()
        },
    );

    let result = SyncEngine::new(&mock, &auth)
        .delta_sync(&db.conn, &|_| {})
        .await
        .expect("delta sync");
    assert_eq!(result.artists_added, 1);
    assert_eq!(result.albums_added, 1);

    let albums = queries::get_all_albums(None, None, None, None, &db)
        .await
        .expect("albums");
    assert_eq!(albums.len(), 1);
    assert_eq!(albums[0].name, "Blue in Green");
    let tracks = queries::get_tracks_by_album("al-1".into(), &db)
        .await
        .expect("tracks");
    assert_eq!(tracks.len(), 1);
    assert_eq!(tracks[0].id, "tr-1");
    let search = queries::search_local("Blue".into(), None, None, None, &db).expect("search");
    assert_eq!(search.albums.len(), 1);

    // Local queued state still reads back after reconciliation.
    let track = queries::get_track_by_id("tr-1".into(), &db)
        .await
        .expect("track lookup")
        .expect("track present");
    assert_eq!(track.title, "Blue in Green");
}
