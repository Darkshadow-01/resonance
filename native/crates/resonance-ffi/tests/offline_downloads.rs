#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(unsafe_code)]

mod common;

use common::{FixtureServer, PASSWORD, SALT, USERNAME};
use resonance_ffi::c_abi::{
    resonance_audio_read_meters, resonance_audio_render_f32, ResonanceAudioHandle, ResonanceMeters,
};
use resonance_ffi::snapshots::{
    DownloadPinKind, SnapshotDownloadState, SnapshotPlaybackPhase, SnapshotSeekKind,
    SnapshotSourceKind, SnapshotSyncPhase, StreamQuality,
};
use resonance_ffi::{FfiError, ResonanceCore};
use resonance_store::open_read_conn;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_offline_{tag}_{nanos}"));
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

fn wait_until(mut condition: impl FnMut() -> bool, tag: &str) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {tag}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn read_meters(core: &ResonanceCore) -> ResonanceMeters {
    let handle = core.audio_engine_handle_ptr() as *const ResonanceAudioHandle;
    let mut meters = ResonanceMeters {
        is_playing: 0,
        position_ms: 0,
        buffered_ms: 0,
        duration_ms: 0,
        peak_left: 0.0,
        peak_right: 0.0,
        underrun_count: 0,
    };
    unsafe {
        resonance_audio_read_meters(handle, &mut meters);
    }
    meters
}

fn pull_until_position(core: &ResonanceCore, target_ms: u64) -> ResonanceMeters {
    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 960];
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        let meters = read_meters(core);
        if meters.position_ms >= target_ms {
            return meters;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for playback position >= {target_ms} ms (at {} ms)",
            meters.position_ms
        );
        thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn core_download_updates_sqlite_pins_and_cap_then_plays_offline() {
    let mut server = FixtureServer::start();
    let root = temp_root("core");
    let core = open_core(&root);
    let creds = core
        .connect_server_with_insecure(
            server.base_url.clone(),
            USERNAME.to_string(),
            PASSWORD.to_string(),
            SALT.to_string(),
            true,
        )
        .expect("connect server");
    core.start_library_sync(creds.clone()).expect("start sync");
    wait_for_sync(&core);

    let expected_bytes = std::fs::metadata(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.flac"),
    )
    .expect("fixture metadata")
    .len();

    // Cap fits one track: the unpinned second download must be evicted, the pinned first stays.
    core.set_download_storage_cap_bytes(expected_bytes + 1024)
        .expect("set cap");
    core.download_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        Some(DownloadPinKind::Album),
        Some("al-01".into()),
    )
    .expect("download pinned track");
    let after_first = core.library_snapshot();
    assert_eq!(after_first.download_count, 1);
    let first_item = after_first
        .downloads
        .iter()
        .find(|item| item.track_id == "tr-01-1")
        .expect("first download snapshot");
    assert_eq!(first_item.state, SnapshotDownloadState::Complete);
    assert_eq!(first_item.downloaded_bytes, expected_bytes);
    assert_eq!(first_item.expected_bytes, Some(expected_bytes));
    assert!(first_item.pinned);

    let final_path = {
        let conn = open_read_conn(&root.join("resonance.sqlite")).expect("read db");
        resonance_store::DownloadsRepo::new(&conn)
            .completed_local_path(&creds.server_id, "tr-01-1")
            .expect("completed path")
            .expect("completed row")
    };
    assert_eq!(
        std::fs::metadata(&final_path).expect("final file").len(),
        expected_bytes
    );
    assert!(!PathBuf::from(format!("{final_path}.part")).exists());

    core.download_track(creds.server_id.clone(), "tr-01-2".into(), None, None)
        .expect("download unpinned track");
    let after_second = core.library_snapshot();
    assert_eq!(after_second.download_count, 1);
    assert!(after_second
        .downloads
        .iter()
        .all(|item| item.track_id == "tr-01-1"));
    assert_eq!(
        core.download_storage_used_bytes().expect("used bytes"),
        expected_bytes
    );
    let conn = open_read_conn(&root.join("resonance.sqlite")).expect("read db");
    assert!(
        resonance_store::DownloadsRepo::new(&conn)
            .completed_local_path(&creds.server_id, "tr-01-2")
            .expect("lookup evicted")
            .is_none(),
        "unpinned over-cap download must be evicted"
    );
    drop(conn);

    // Pinned downloads cannot be deleted directly.
    let err = core
        .delete_download(creds.server_id.clone(), "tr-01-1".into())
        .expect_err("pinned download delete must fail");
    match err {
        FfiError::Failure { code, detail, .. } => {
            assert_eq!(code, "InvalidState");
            assert!(detail.contains("pinned"));
        }
    }
    assert_eq!(core.library_snapshot().download_count, 1);

    // Offline playback: the fixture server is gone, so only the completed local file can play.
    server.stop();
    core.play_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Original,
        1.0,
    )
    .expect("play offline download");
    let selected = core.playback_snapshot();
    assert_eq!(
        selected.source_kind,
        Some(SnapshotSourceKind::LocalDownload)
    );
    assert_eq!(
        selected.source_summary.as_deref(),
        Some("Local download · FLAC")
    );
    assert_eq!(selected.seek_kind, SnapshotSeekKind::ExactLocal);
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "offline local download playing",
    );
    let meters = pull_until_position(&core, 150);
    assert!(meters.duration_ms >= 4_900);
    assert!(
        meters.peak_left != 0.0 || meters.peak_right != 0.0,
        "expected decoded peaks from offline FLAC"
    );
    assert_eq!(core.playback_snapshot().error_message, None);

    core.pause();
    let removed = core
        .delete_download_entity(
            creds.server_id.clone(),
            DownloadPinKind::Album,
            "al-01".into(),
        )
        .expect("delete album download entity");
    assert_eq!(removed, 1);
    assert!(core.library_snapshot().downloads.is_empty());
    assert!(
        !Path::new(&final_path).exists(),
        "delete must remove final file"
    );
    let conn = open_read_conn(&root.join("resonance.sqlite")).expect("read db");
    assert!(resonance_store::DownloadsRepo::new(&conn)
        .completed_local_path(&creds.server_id, "tr-01-1")
        .expect("lookup deleted")
        .is_none());
    drop(conn);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
    let _ = server;
}
