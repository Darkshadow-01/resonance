#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(unsafe_code)]

mod common;

use common::{FixtureServer, PASSWORD, SALT, USERNAME};
use resonance_ffi::c_abi::{
    resonance_audio_read_meters, resonance_audio_render_f32, ResonanceAudioHandle,
    ResonanceMeters,
};
use resonance_ffi::snapshots::{
    SnapshotPlaybackPhase, SnapshotSeekKind, SnapshotSourceKind, SnapshotSyncPhase,
    StreamQuality,
};
use resonance_ffi::{FfiError, ResonanceCore};
use resonance_store::open_write_conn;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_remote_{tag}_{nanos}"));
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

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.flac")
}

fn connect_and_sync(core: &ResonanceCore, server: &FixtureServer) -> resonance_ffi::snapshots::ServerCredentials {
    let creds = core
        .connect_server(
            server.base_url.clone(),
            USERNAME.to_string(),
            PASSWORD.to_string(),
            SALT.to_string(),
        )
        .expect("connect server");
    core.start_library_sync(creds.clone()).expect("start sync");
    wait_for_sync(core);
    creds
}

#[test]
fn synced_track_streams_original_quality_range_http_through_core_and_metrics_advance() {
    let server = FixtureServer::start();
    let root = temp_root("original");
    let core = open_core(&root);
    let creds = connect_and_sync(&core, &server);

    core.play_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Original,
        1.0,
    )
    .expect("play synced track");

    let initial = core.playback_snapshot();
    assert_eq!(initial.current_track_id.as_deref(), Some("tr-01-1"));
    assert_eq!(initial.title.as_deref(), Some("Track 1"));
    assert_eq!(initial.artist.as_deref(), Some("Fixture Artist"));
    assert_eq!(initial.album.as_deref(), Some("Album 01"));
    assert_eq!(initial.seek_kind, SnapshotSeekKind::RangeHttp);
    assert_eq!(initial.source_kind, Some(SnapshotSourceKind::RemoteOriginal));
    assert_eq!(
        initial.source_summary.as_deref(),
        Some("Remote original · FLAC")
    );
    assert!(initial.is_buffering);

    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "remote track started",
    );
    let playing = core.playback_snapshot();
    assert_eq!(playing.error_message, None);
    assert_eq!(playing.source_kind, Some(SnapshotSourceKind::RemoteOriginal));
    assert_eq!(
        playing.source_summary.as_deref(),
        Some("Remote original · FLAC")
    );
    let signal = playing.signal_summary.expect("signal summary");
    assert!(signal.contains("48.0 kHz"), "unexpected signal summary: {signal}");
    assert_eq!(playing.duration_ms, 5_000);

    let meters = pull_until_position(&core, 250);
    assert_ne!(meters.is_playing, 0);
    assert!(meters.duration_ms >= 4_900);
    assert!(
        meters.peak_left != 0.0 || meters.peak_right != 0.0,
        "expected decoded peaks from streamed FLAC"
    );

    let requests = server.request_log.lock().expect("request log").clone();
    assert!(requests.iter().any(|p| p == "/rest/stream"));
    let stream_requests = server
        .stream_request_log
        .lock()
        .expect("stream log")
        .clone();
    assert!(
        stream_requests
            .iter()
            .any(|r| r == "HEAD /rest/stream id=tr-01-1 format=raw range="),
        "unexpected stream requests: {stream_requests:?}"
    );
    assert!(
        stream_requests
            .iter()
            .any(|r| r == "GET /rest/stream id=tr-01-1 format=raw range=bytes=0-74073"),
        "expected bounded byte range GET: {stream_requests:?}"
    );

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn completed_local_download_is_preferred_over_original_remote_stream() {
    let server = FixtureServer::start();
    let root = temp_root("download_precedence");
    let core = open_core(&root);
    let creds = connect_and_sync(&core, &server);

    let local_path = fixture_path().to_string_lossy().into_owned();
    {
        let conn = open_write_conn(&root.join("resonance.sqlite")).expect("open writable db");
        let sql = format!(
            "INSERT OR REPLACE INTO downloads (
                server_id, track_id, state, part_path, final_path, expected_bytes,
                downloaded_bytes, sha256_hex, last_accessed_ms, completed_at_ms
             ) VALUES ('{}', 'tr-01-1', 'complete', '{p}', '{p}', 74074, 74074, NULL, 0, 0)",
            creds.server_id.replace('\'', "''"),
            p = local_path.replace('\'', "''"),
        );
        conn.execute(&sql, []).expect("insert completed download");
    }

    core.play_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Original,
        1.0,
    )
    .expect("play downloaded track");

    let selected = core.playback_snapshot();
    assert_eq!(selected.source_kind, Some(SnapshotSourceKind::LocalDownload));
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
        "local download started",
    );
    let meters = pull_until_position(&core, 120);
    assert!(meters.duration_ms >= 4_900);
    assert!(
        server
            .stream_request_log
            .lock()
            .expect("stream log")
            .is_empty(),
        "completed local download must not open a remote stream"
    );

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn remote_stream_failure_surfaces_error_state_and_retry_plays_without_fake_progress() {
    let server = FixtureServer::start();
    let root = temp_root("retry");
    let core = open_core(&root);
    let creds = connect_and_sync(&core, &server);
    server.set_stream_failure(true);

    let error = core
        .play_track(
            creds.server_id.clone(),
            "tr-01-1".into(),
            StreamQuality::Original,
            1.0,
        )
        .expect_err("failing stream must fail play_track");
    match error {
        FfiError::Failure { code, detail, .. } => {
            assert_eq!(code, "Network");
            assert!(!detail.contains(&creds.token_hex));
            assert!(!detail.contains(&creds.salt));
        }
    }

    let failed = core.playback_snapshot();
    assert_eq!(failed.phase, SnapshotPlaybackPhase::Ended);
    assert!(!failed.is_playing);
    assert!(!failed.is_buffering);
    assert!(failed.error_message.is_some());
    assert_eq!(failed.signal_summary, None);

    // Play on an errored track retries instead of reporting playback without audio.
    core.play();
    let after_play_attempt = core.playback_snapshot();
    assert_eq!(after_play_attempt.phase, SnapshotPlaybackPhase::Ended);
    assert!(!after_play_attempt.is_playing);
    assert!(!after_play_attempt.is_buffering);
    assert!(read_meters(&core).is_playing == 0);

    server.set_stream_failure(false);
    core.retry_playback().expect("retry opens stream");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "retry track started",
    );
    let recovered = core.playback_snapshot();
    assert_eq!(recovered.error_message, None);
    assert_eq!(recovered.source_kind, Some(SnapshotSourceKind::RemoteOriginal));
    let meters = pull_until_position(&core, 120);
    assert_ne!(meters.is_playing, 0);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
