#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{FixtureServer, ALBUM_COUNT, PASSWORD, SALT, USERNAME};
use resonance_ffi::snapshots::{AlbumPage, AlbumPageCursor, SnapshotSyncPhase};
use resonance_ffi::{FfiError, ResonanceCore};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_server_{tag}_{nanos}"));
    std::fs::create_dir_all(dir.join("downloads")).expect("create downloads");
    std::fs::create_dir_all(dir.join("covers")).expect("create covers");
    dir
}

fn open_core(root: &Path) -> Arc<ResonanceCore> {
    ResonanceCore::open(
        root.join("resonance.sqlite").to_string_lossy().into_owned(),
        root.join("downloads").to_string_lossy().into_owned(),
        root.join("covers").to_string_lossy().into_owned(),
    )
    .expect("open core")
}

fn wait_for_sync(core: &ResonanceCore) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let snap = core.library_snapshot();
        if !snap.syncing && snap.sync_phase != SnapshotSyncPhase::Idle {
            assert_eq!(
                snap.sync_phase,
                SnapshotSyncPhase::Complete,
                "sync error: {:?}",
                snap.sync_error
            );
            assert_eq!(snap.sync_error, None);
            return;
        }
        assert!(Instant::now() < deadline, "sync timed out: {snap:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn saved_server_reconnect_pings_uses_policy_and_redacts_secrets() {
    let mut server = FixtureServer::start();
    let root = temp_root("saved_reconnect");
    let core = open_core(&root);

    // Public cleartext stays refused while Require HTTPS is on.
    let public_saved = resonance_ffi::snapshots::ServerCredentials {
        server_id: "http://music.example.com::listener".into(),
        server_url: "http://music.example.com".into(),
        username: "listener".into(),
        token_hex: "0123456789abcdef0123456789abcdef".into(),
        salt: "cafe-salt".into(),
    };
    let blocked = core
        .connect_saved_server(public_saved, true)
        .expect_err("public HTTP must respect Require HTTPS");
    match blocked {
        FfiError::Failure { detail, .. } => {
            assert!(detail.contains("HTTPS is required for public servers"));
            assert!(!detail.contains("0123456789abcdef0123456789abcdef"));
            assert!(!detail.contains("cafe-salt"));
        }
    }

    let creds = core
        .connect_server_with_insecure(
            server.base_url.clone(),
            USERNAME.to_string(),
            PASSWORD.to_string(),
            SALT.to_string(),
            true,
        )
        .expect("connect server");
    assert!(core
        .server_allow_insecure(creds.server_id.clone())
        .expect("read allow_insecure"));
    assert!(!core
        .server_allow_insecure("https://unknown.example::nobody".into())
        .expect("unknown server defaults to false"));
    let pings_before = server
        .request_log
        .lock()
        .expect("request log")
        .iter()
        .filter(|path| path.as_str() == "/rest/ping")
        .count();

    // A saved cleartext server still needs explicit per-connection acknowledgement.
    let no_ack = core
        .connect_saved_server(creds.clone(), false)
        .expect_err("cleartext HTTP requires acknowledgement");
    match no_ack {
        FfiError::Failure { detail, .. } => {
            assert!(detail.contains("cleartext HTTP requires explicit permission"));
        }
    }

    // Wrong stored token fails safely without echoing token or salt.
    let mut wrong = creds.clone();
    wrong.token_hex = "ffffffffffffffffffffffffffffffff".into();
    let rejected = core
        .connect_saved_server(wrong, true)
        .expect_err("wrong token must fail");
    match rejected {
        FfiError::Failure { code, detail, .. } => {
            assert_eq!(code, "Auth");
            assert!(!detail.contains("ffffffffffffffffffffffffffffffff"));
            assert!(!detail.contains(SALT));
        }
    }

    let reconnected = core
        .connect_saved_server(creds.clone(), true)
        .expect("saved server reconnect");
    assert_eq!(reconnected.server_id, creds.server_id);
    assert_eq!(reconnected.token_hex, creds.token_hex);
    let pings_after = server
        .request_log
        .lock()
        .expect("request log")
        .iter()
        .filter(|path| path.as_str() == "/rest/ping")
        .count();
    assert!(pings_after >= pings_before + 2);
    let snapshot = core.library_snapshot();
    assert_eq!(
        snapshot.active_server_id.as_deref(),
        Some(creds.server_id.as_str())
    );
    assert!(snapshot.cleartext_http);

    drop(core);
    server.stop();
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn connect_sync_then_page_two_from_sqlite_and_restore_offline() {
    let mut server = FixtureServer::start();
    let root = temp_root("library");
    let core = open_core(&root);

    // Wrong password: safe auth error that never echoes secret material.
    let bad = core
        .connect_server_with_insecure(
            server.base_url.clone(),
            USERNAME.to_string(),
            "wrong-password".to_string(),
            SALT.to_string(),
            true,
        )
        .expect_err("wrong password must fail");
    match bad {
        FfiError::Failure { code, detail, .. } => {
            assert_eq!(code, "Auth");
            assert!(!detail.contains("wrong-password"));
            assert!(!detail.contains(SALT));
        }
    }

    // Invalid URL is rejected with a generic, non-secret error.
    let invalid_url = core
        .connect_server(
            "not a valid url".to_string(),
            USERNAME.to_string(),
            PASSWORD.to_string(),
            SALT.to_string(),
        )
        .expect_err("invalid URL must fail");
    match invalid_url {
        FfiError::Failure { detail, .. } => {
            assert!(!detail.contains("not a valid url"));
            assert!(!detail.contains(PASSWORD));
        }
    }

    let creds = core
        .connect_server_with_insecure(
            server.base_url.clone(),
            USERNAME.to_string(),
            PASSWORD.to_string(),
            SALT.to_string(),
            true,
        )
        .expect("connect server");
    assert_eq!(creds.token_hex, common::expected_token());
    assert_eq!(
        creds.server_id,
        format!("{}::{}", server.base_url, USERNAME).to_lowercase()
    );
    let connected = core.library_snapshot();
    assert_eq!(
        connected.active_server_id.as_deref(),
        Some(creds.server_id.as_str())
    );

    core.start_library_sync(creds.clone()).expect("start sync");
    wait_for_sync(&core);

    let snapshot = core.library_snapshot();
    assert_eq!(snapshot.sync_phase, SnapshotSyncPhase::Complete);
    assert!(!snapshot.syncing);
    assert_eq!(snapshot.sync_error, None);
    assert_eq!(snapshot.album_count, ALBUM_COUNT as u64);
    assert_eq!(snapshot.artist_count, 2);
    assert_eq!(snapshot.track_count, (ALBUM_COUNT * 2) as u64);
    assert!(snapshot.sync_completed >= (ALBUM_COUNT * 2) as u64);

    let log = server.request_log.lock().expect("request log").clone();
    assert!(log.iter().any(|p| p == "/rest/getArtists"));
    assert!(log.iter().any(|p| p == "/rest/getAlbumList2"));
    assert!(log.iter().any(|p| p == "/rest/getAlbum"));

    // Keyset page 1 and 2 directly from SQLite, stable ordering and unique ids.
    let page_size = 12u32;
    let page1: AlbumPage = core
        .albums_page(creds.server_id.clone(), page_size, None, None)
        .expect("page 1");
    assert_eq!(page1.items.len(), page_size as usize);
    assert_eq!(page1.items[0].name, "Album 01");
    let cursor1: AlbumPageCursor = page1.next_cursor.clone().expect("page 1 next cursor");
    assert!(page1.items.windows(2).all(|w| w[0].id != w[1].id));

    let page2 = core
        .albums_page(
            creds.server_id.clone(),
            page_size,
            Some(cursor1.sort_value.clone()),
            Some(cursor1.tie_breaker_id.clone()),
        )
        .expect("page 2");
    assert_eq!(page2.items.len(), page_size as usize);
    assert_eq!(page2.items[0].name, "Album 13");
    let cursor2 = page2.next_cursor.clone().expect("page 2 next cursor");

    let page3 = core
        .albums_page(
            creds.server_id.clone(),
            page_size,
            Some(cursor2.sort_value.clone()),
            Some(cursor2.tie_breaker_id.clone()),
        )
        .expect("page 3");
    assert_eq!(page3.items.len(), ALBUM_COUNT - 24);
    assert_eq!(page3.items[0].name, "Album 25");
    assert!(page3.next_cursor.is_none());

    let cover_uri = core
        .cover_art_url("al-01".to_string(), 256)
        .expect("cover uri")
        .expect("cover uri present");
    assert!(cover_uri.starts_with("file://"));
    assert!(!cover_uri.contains("/rest/getCoverArt"));
    assert!(!cover_uri.contains("token"));
    let cover_path = core
        .cover_art_path("al-01".to_string(), 256)
        .expect("cover path")
        .expect("cover path present");
    assert_eq!(
        std::fs::read(&cover_path)
            .expect("cached cover bytes")
            .len(),
        8
    );
    // Second lookup is served from the exact-size cache.
    assert_eq!(
        core.cover_art_path("al-01".to_string(), 256)
            .expect("cached"),
        Some(cover_path)
    );

    // Reopen offline: restored vault credentials and existing SQLite rows page again.
    drop(core);
    server.stop();
    let reopened = open_core(&root);
    reopened
        .restore_server(creds.clone())
        .expect("restore server");
    let restored = reopened.library_snapshot();
    assert_eq!(
        restored.active_server_id.as_deref(),
        Some(creds.server_id.as_str())
    );
    assert_eq!(restored.album_count, ALBUM_COUNT as u64);
    assert_eq!(restored.track_count, (ALBUM_COUNT * 2) as u64);
    assert_eq!(restored.sync_phase, SnapshotSyncPhase::Idle);

    let offline_page2 = reopened
        .albums_page(
            creds.server_id.clone(),
            page_size,
            Some(cursor1.sort_value),
            Some(cursor1.tie_breaker_id),
        )
        .expect("offline page 2");
    assert_eq!(offline_page2.items.len(), page_size as usize);
    assert_eq!(offline_page2.items[0].name, "Album 13");

    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}
