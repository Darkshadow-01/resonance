#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use common::{FixtureServer, PASSWORD, SALT, USERNAME};
use resonance_ffi::snapshots::{SnapshotPlaybackPhase, SnapshotSourceKind, SnapshotSyncPhase};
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
    let dir = std::env::temp_dir().join(format!("resonance_offline_completion_{tag}_{nanos}"));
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
            return;
        }
        assert!(Instant::now() < deadline, "sync timed out: {snap:?}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn offline_search_cached_cover_and_download_queue_work_without_credentials() {
    let mut server = FixtureServer::start();
    let root = temp_root("search_cover_playback");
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

    let online_album = core
        .search_local(creds.server_id.clone(), "Album 01".into(), 20)
        .expect("online search albums");
    assert!(online_album.albums.iter().any(|album| album.id == "al-01"));
    let online_tracks = core
        .search_local(creds.server_id.clone(), "Track 1".into(), 20)
        .expect("online search tracks");
    assert!(online_tracks
        .tracks
        .iter()
        .any(|track| track.id == "tr-01-1"));

    let online_cover = core
        .cover_art_url("al-01".into(), 256)
        .expect("online cover")
        .expect("online cover present");
    let cached_path = core
        .cover_art_path("al-01".into(), 256)
        .expect("cached cover path")
        .expect("cached cover present");

    core.download_track(creds.server_id.clone(), "tr-01-1".into(), None, None)
        .expect("download track");

    drop(core);
    server.stop();

    // Reopen with no credentials restored: synced rows, cached art, and the completed
    // download are still usable offline.
    let offline = open_core(&root);
    let offline_album = offline
        .search_local(creds.server_id.clone(), "Album 01".into(), 20)
        .expect("offline search albums");
    assert!(offline_album.albums.iter().any(|album| album.id == "al-01"));
    let offline_tracks = offline
        .search_local(creds.server_id.clone(), "Track 1".into(), 20)
        .expect("offline search tracks");
    assert!(offline_tracks
        .tracks
        .iter()
        .any(|track| track.id == "tr-01-1"));

    assert_eq!(
        offline
            .cover_art_url("al-01".into(), 256)
            .expect("offline cached cover url"),
        Some(online_cover.clone())
    );
    assert_eq!(
        offline
            .cover_art_path("al-01".into(), 256)
            .expect("offline cached cover path"),
        Some(cached_path)
    );
    assert_eq!(
        offline
            .cached_cover_art_url("al-01".into(), 256)
            .expect("offline cache-only cover url"),
        Some(online_cover.clone())
    );
    assert!(offline
        .cached_cover_art_url("missing-cover".into(), 256)
        .expect("offline uncached cache-only cover")
        .is_none());
    assert!(
        offline.cover_art_url("missing-cover".into(), 256).is_err()
            || offline
                .cover_art_url("missing-cover".into(), 256)
                .expect("offline uncached cover")
                .is_none()
    );

    // A queue of downloaded tracks plays offline with no active server session.
    offline
        .play_tracks(
            creds.server_id.clone(),
            vec!["tr-01-1".into()],
            0,
            resonance_ffi::snapshots::StreamQuality::Original,
            resonance_ffi::snapshots::SnapshotReplayGainMode::Album,
        )
        .expect("offline downloaded queue plays");
    let selected = offline.playback_snapshot();
    assert_eq!(
        selected.source_kind,
        Some(SnapshotSourceKind::LocalDownload)
    );
    assert_eq!(
        selected.source_summary.as_deref(),
        Some("Local download · FLAC")
    );

    // A non-downloaded track is unavailable offline and fails clearly.
    let unavailable = offline
        .play_track(
            creds.server_id.clone(),
            "tr-01-2".into(),
            resonance_ffi::snapshots::StreamQuality::Original,
            1.0,
        )
        .expect_err("non-downloaded track unavailable offline");
    match unavailable {
        FfiError::Failure { code, .. } => assert_eq!(code, "InvalidState"),
    }
    let failed = offline.playback_snapshot();
    assert_eq!(failed.phase, SnapshotPlaybackPhase::Ended);
    assert!(failed.error_message.is_some());

    drop(offline);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn enabled_scrobble_queues_once_at_threshold_and_replays_once() {
    let mut server = FixtureServer::start();
    let root = temp_root("scrobble");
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

    // Default off: progress never queues a scrobble.
    core.play_track(
        server_id.clone(),
        "tr-01-1".into(),
        resonance_ffi::snapshots::StreamQuality::Original,
        1.0,
    )
    .expect("play track");
    assert!(!core
        .report_playback_position(60_000)
        .expect("disabled report"));
    assert_eq!(core.library_snapshot().outbox_pending, 0);

    core.set_scrobble_enabled(true).expect("enable scrobble");
    assert!(!core
        .report_playback_position(59_999)
        .expect("below threshold"));
    assert_eq!(core.library_snapshot().outbox_pending, 0);

    // Queue while the network is down; half of 120s = 60s threshold.
    server.set_offline(true);
    assert!(core
        .report_playback_position(60_000)
        .expect("threshold reached"));
    assert_eq!(core.library_snapshot().outbox_pending, 1);
    assert!(!core
        .report_playback_position(90_000)
        .expect("duplicate report"));
    assert_eq!(core.library_snapshot().outbox_pending, 1);

    let offline_flush = core
        .flush_outbox(server_id.clone(), false)
        .expect("offline flush");
    assert_eq!(offline_flush.retried, 1);
    assert_eq!(offline_flush.pending, 1);

    server.set_offline(false);
    let recovered = core
        .flush_outbox(server_id.clone(), true)
        .expect("reconnect flush");
    assert_eq!(recovered.applied, 1);
    assert_eq!(recovered.pending, 0);

    // A subsequent pass does not replay the already-applied scrobble.
    let noop = core
        .flush_outbox(server_id.clone(), true)
        .expect("idempotent flush");
    assert_eq!(noop.applied, 0);
    let applied = server.applied_mutations.lock().unwrap().clone();
    assert_eq!(
        applied
            .iter()
            .filter(|record| record.endpoint == "scrobble")
            .count(),
        1
    );

    drop(core);
    server.stop();
    let _ = std::fs::remove_dir_all(root);
}
