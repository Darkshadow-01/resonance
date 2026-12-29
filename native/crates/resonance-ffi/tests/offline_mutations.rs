#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{FixtureServer, PASSWORD, SALT, USERNAME};
use resonance_ffi::ResonanceCore;
use resonance_store::{open_read_conn, LibraryReader, OutboxRepo};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_outbox_{tag}_{nanos}"));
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
        if !snap.syncing && snap.sync_phase != resonance_ffi::snapshots::SnapshotSyncPhase::Idle {
            assert_eq!(
                snap.sync_phase,
                resonance_ffi::snapshots::SnapshotSyncPhase::Complete,
                "sync error: {:?}",
                snap.sync_error
            );
            return;
        }
        assert!(Instant::now() < deadline, "sync timed out: {snap:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn offline_mutations_survive_restart_flush_once_and_surface_conflicts() {
    let mut server = FixtureServer::start();
    let root = temp_root("reconnect");
    let core = open_core(&root);
    let creds = core
        .connect_server_with_insecure(
            server.base_url.clone(),
            USERNAME.to_string(),
            PASSWORD.to_string(),
            SALT.to_string(),
            true,
        )
        .expect("connect");
    core.start_library_sync(creds.clone()).expect("sync");
    wait_for_sync(&core);

    // Simulate connectivity loss: mutations still apply optimistically to SQLite.
    server.set_offline(true);
    let server_id = creds.server_id.clone();
    core.set_track_starred(server_id.clone(), "tr-01-1".into(), true)
        .expect("offline star");
    core.set_track_rating(server_id.clone(), "tr-01-1".into(), 4)
        .expect("offline rating");
    core.scrobble_track(server_id.clone(), "tr-01-1".into(), 1_700_000_000_000)
        .expect("offline scrobble");
    let local_playlist = core
        .create_playlist(
            server_id.clone(),
            "Offline Mix".into(),
            vec!["tr-01-1".into(), "tr-01-2".into()],
        )
        .expect("offline create playlist");
    assert!(local_playlist.starts_with("local-"));
    core.add_playlist_track(server_id.clone(), local_playlist.clone(), "tr-01-2".into())
        .expect("offline add track");
    core.remove_playlist_track(server_id.clone(), local_playlist.clone(), 0)
        .expect("offline remove track");

    let snap = core.library_snapshot();
    assert_eq!(snap.outbox_pending, 6);
    assert_eq!(snap.outbox_failed, 0);
    assert_eq!(snap.outbox_last_error, None);

    // First offline flush marks the head op retryable with backoff, without losing it.
    let offline_flush = core
        .flush_outbox(server_id.clone(), false)
        .expect("offline flush");
    assert_eq!(offline_flush.applied, 0);
    assert_eq!(offline_flush.retried, 1);
    assert_eq!(offline_flush.pending, 6);
    // Backoff prevents immediate hammering until connectivity is explicitly restored.
    let backoff_flush = core
        .flush_outbox(server_id.clone(), false)
        .expect("backoff flush");
    assert_eq!(backoff_flush.applied, 0);
    assert_eq!(backoff_flush.retried, 0);

    // Restart while still offline: local edits and pending outbox survive.
    drop(core);
    let restarted = open_core(&root);
    restarted.restore_server(creds.clone()).expect("restore");
    let restored = restarted.library_snapshot();
    assert_eq!(restored.outbox_pending, 6);
    {
        let conn = open_read_conn(&root.join("resonance.sqlite")).unwrap();
        let track = LibraryReader::new(&conn)
            .track(&server_id, "tr-01-1")
            .unwrap()
            .expect("track");
        assert!(track.starred_at_ms.is_some());
        assert_eq!(track.rating, Some(4));
        let (playlist_id, count): (String, i64) = conn
            .query_row(
                "SELECT id, track_count FROM playlists WHERE server_id = ?1",
                [&server_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(playlist_id.starts_with("local-"));
        assert_eq!(count, 2);
    }

    // Reconnect: apply-then-503 once on an idempotent star proves transient
    // retry is safe under standard Subsonic semantics (no nonstandard key).
    server.set_offline(false);
    server.set_apply_then_fail_once(true);
    let first_online = restarted
        .flush_outbox(server_id.clone(), true)
        .expect("first online flush");
    assert_eq!(first_online.applied, 0);
    assert_eq!(first_online.retried, 1);
    assert_eq!(first_online.pending, 6);
    let second_online = restarted
        .flush_outbox(server_id.clone(), true)
        .expect("second online flush");
    assert_eq!(second_online.applied, 6);
    assert_eq!(second_online.pending, 0);
    assert_eq!(second_online.failed_total, 0);

    let requests = server.mutation_requests.lock().unwrap().clone();
    let star_requests: Vec<_> = requests
        .iter()
        .filter(|r| r.params.get("id").map(String::as_str) == Some("tr-01-1") && r.endpoint == "star")
        .collect();
    assert_eq!(star_requests.len(), 3);
    assert!(
        requests
            .iter()
            .all(|r| !r.params.contains_key("idempotencyKey")),
        "requests must use standard Subsonic parameters only"
    );

    let applied = server.applied_mutations.lock().unwrap().clone();
    assert_eq!(applied.len(), 7);
    assert_eq!(
        applied
            .iter()
            .filter(|r| r.endpoint == "star")
            .count(),
        2,
        "idempotent star is retried safely after ambiguous failure"
    );
    assert_eq!(
        applied
            .iter()
            .filter(|r| r.endpoint == "setRating")
            .count(),
        1
    );
    assert!(applied.iter().any(|r| r.endpoint == "scrobble"));
    let add = applied
        .iter()
        .find(|r| r.params.contains_key("songIdToAdd"))
        .expect("add playlist mutation");
    assert_eq!(
        add.params.get("playlistId").map(String::as_str),
        Some("pl-remote-1")
    );
    assert_eq!(
        add.params.get("songIdToAdd").map(String::as_str),
        Some("tr-01-2")
    );
    let remove = applied
        .iter()
        .find(|r| r.params.contains_key("songIndexToRemove"))
        .expect("remove playlist mutation");
    assert_eq!(
        remove.params.get("playlistId").map(String::as_str),
        Some("pl-remote-1")
    );
    assert_eq!(
        remove.params.get("songIndexToRemove").map(String::as_str),
        Some("0")
    );

    // Local playlist id was resolved and SQLite outbox is empty.
    {
        let conn = open_read_conn(&root.join("resonance.sqlite")).unwrap();
        let playlist_id: String = conn
            .query_row(
                "SELECT id FROM playlists WHERE server_id = ?1",
                [&server_id],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(playlist_id, "pl-remote-1");
        let outbox = OutboxRepo::new(&conn);
        assert_eq!(outbox.counts(&server_id).unwrap().pending, 0);
    }
    let snap = restarted.library_snapshot();
    assert_eq!(snap.outbox_pending, 0);
    assert_eq!(snap.outbox_failed, 0);
    assert_eq!(snap.outbox_last_error, None);

    // Conflict: server rejects, local edit stays applied, failed op + error remain visible.
    server.set_conflict(true);
    restarted
        .set_track_starred(server_id.clone(), "tr-01-1".into(), false)
        .expect("local unstar");
    let conflicted = restarted
        .flush_outbox(server_id.clone(), true)
        .expect("conflict flush");
    assert_eq!(conflicted.failed, 1);
    assert_eq!(conflicted.failed_total, 1);
    assert_eq!(conflicted.pending, 0);
    let snap = restarted.library_snapshot();
    assert_eq!(snap.outbox_failed, 1);
    assert!(
        snap.outbox_last_error
            .as_deref()
            .is_some_and(|e| e.contains("conflict")),
        "error should surface conflict: {:?}",
        snap.outbox_last_error
    );
    {
        let conn = open_read_conn(&root.join("resonance.sqlite")).unwrap();
        let track = LibraryReader::new(&conn)
            .track(&server_id, "tr-01-1")
            .unwrap()
            .expect("track");
        assert_eq!(track.starred_at_ms, None, "local optimistic unstar preserved");
        let failed = OutboxRepo::new(&conn).fetch_failed(&server_id).unwrap();
        assert_eq!(failed.len(), 1);
        assert!(failed[0].payload_json.contains("\"starred\":false"));
    }
    let applied_before_retry = server.applied_mutations.lock().unwrap().len();
    assert_eq!(applied_before_retry, 7, "conflict must not be applied");

    // Explicit recovery retries the failed op without losing its payload.
    server.set_conflict(false);
    assert_eq!(
        restarted
            .retry_failed_mutations(server_id.clone())
            .expect("retry failed"),
        1
    );
    let recovered = restarted
        .flush_outbox(server_id.clone(), true)
        .expect("recovered flush");
    assert_eq!(recovered.applied, 1);
    assert_eq!(recovered.failed_total, 0);
    assert_eq!(server.applied_mutations.lock().unwrap().len(), 8);
    assert_eq!(
        restarted
            .library_snapshot()
            .outbox_failed,
        0
    );
    assert_eq!(restarted.library_snapshot().outbox_last_error, None);

    drop(restarted);
    server.stop();
    let _ = std::fs::remove_dir_all(root);
}


#[test]
fn ambiguous_playlist_create_after_apply_is_not_blindly_retried() {
    let mut server = FixtureServer::start();
    let root = temp_root("ambiguous_playlist");
    let core = open_core(&root);
    let creds = core
        .connect_server_with_insecure(
            server.base_url.clone(),
            USERNAME.to_string(),
            PASSWORD.to_string(),
            SALT.to_string(),
            true,
        )
        .expect("connect");
    core.start_library_sync(creds.clone()).expect("sync");
    wait_for_sync(&core);

    let server_id = creds.server_id.clone();
    core.create_playlist(server_id.clone(), "Once Only".into(), vec!["tr-01-1".into()])
        .expect("queue playlist create");
    assert_eq!(core.library_snapshot().outbox_pending, 1);

    // Server applies createPlaylist then responds 503. Standard Subsonic has no
    // idempotency key, so the client must not auto-retry and create a duplicate.
    server.set_apply_then_fail_once(true);
    let first = core
        .flush_outbox(server_id.clone(), true)
        .expect("first flush");
    assert_eq!(first.applied, 0);
    assert_eq!(first.failed, 1);
    assert_eq!(first.retried, 0);
    assert_eq!(first.pending, 0);

    let second = core
        .flush_outbox(server_id.clone(), true)
        .expect("second flush");
    assert_eq!(second.applied, 0);
    assert_eq!(second.pending, 0);

    let applied = server.applied_mutations.lock().unwrap().clone();
    assert_eq!(applied.len(), 1, "apply-then-503 must not duplicate createPlaylist");
    assert_eq!(applied[0].endpoint, "createPlaylist");
    let snap = core.library_snapshot();
    assert_eq!(snap.outbox_failed, 1);
    assert!(
        snap.outbox_last_error
            .as_deref()
            .is_some_and(|e| e.contains("ambiguous")),
        "ambiguous failure should be visible: {:?}",
        snap.outbox_last_error
    );

    drop(core);
    server.stop();
    let _ = std::fs::remove_dir_all(root);
}
