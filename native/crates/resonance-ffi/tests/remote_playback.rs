#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(unsafe_code)]

mod common;

use common::{FixtureServer, PASSWORD, SALT, USERNAME};
use resonance_ffi::c_abi::{
    resonance_audio_read_meters, resonance_audio_render_f32, ResonanceAudioHandle, ResonanceMeters,
};
use resonance_ffi::snapshots::{
    SnapshotPlaybackPhase, SnapshotSeekKind, SnapshotSourceKind, SnapshotSyncPhase, StreamQuality,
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

fn fixture_len(name: &str) -> usize {
    std::fs::metadata(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .expect("fixture metadata")
    .len() as usize
}

fn connect_and_sync(
    core: &ResonanceCore,
    server: &FixtureServer,
) -> resonance_ffi::snapshots::ServerCredentials {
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
    assert_eq!(
        initial.source_kind,
        Some(SnapshotSourceKind::RemoteOriginal)
    );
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
    assert_eq!(
        playing.source_kind,
        Some(SnapshotSourceKind::RemoteOriginal)
    );
    assert_eq!(
        playing.source_summary.as_deref(),
        Some("Remote original · FLAC")
    );
    let signal = playing.signal_summary.expect("signal summary");
    assert!(
        signal.contains("48.0 kHz"),
        "unexpected signal summary: {signal}"
    );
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
fn original_quality_default_streams_flac_aac_and_mp3_originals_without_transcoding() {
    let server = FixtureServer::start();
    let flac_len = fixture_len("tone.flac");
    let aac_len = fixture_len("tone.m4a");
    let mp3_len = fixture_len("tone.mp3");
    let cases = [
        ("al-01", "tr-01-1", "Album 01", "FLAC", flac_len),
        ("al-31", "tr-31-1", "Album 31", "AAC", aac_len),
        ("al-32", "tr-32-1", "Album 32", "MP3", mp3_len),
    ];

    for (album_id, track_id, album_title, codec, bytes_len) in cases {
        let root = temp_root(&format!("original_format_{codec}"));
        let core = open_core(&root);
        let creds = connect_and_sync(&core, &server);

        let tracks = core
            .album_tracks(creds.server_id.clone(), album_id.into())
            .expect("album tracks");
        let first = tracks.first().expect("first album track");
        assert_eq!(first.id, track_id);
        assert_eq!(first.codec, codec);
        assert_eq!(first.title, "Track 1");

        core.play_track(
            creds.server_id.clone(),
            track_id.into(),
            StreamQuality::default(),
            1.0,
        )
        .expect("default original play");

        let initial = core.playback_snapshot();
        assert_eq!(initial.current_track_id.as_deref(), Some(track_id));
        assert_eq!(initial.title.as_deref(), Some("Track 1"));
        assert_eq!(initial.artist.as_deref(), Some("Fixture Artist"));
        assert_eq!(initial.album.as_deref(), Some(album_title));
        assert_eq!(initial.seek_kind, SnapshotSeekKind::RangeHttp);
        assert_eq!(
            initial.source_kind,
            Some(SnapshotSourceKind::RemoteOriginal)
        );
        assert_eq!(
            initial.source_summary.as_deref(),
            Some(format!("Remote original · {codec}").as_str())
        );

        wait_until(
            || {
                let snap = core.playback_snapshot();
                snap.current_track_id.as_deref() == Some(track_id)
                    && snap.phase == SnapshotPlaybackPhase::Playing
                    && !snap.is_buffering
                    && snap.error_message.is_none()
            },
            "remote original playing",
        );
        let playing = core.playback_snapshot();
        assert_eq!(
            playing.source_kind,
            Some(SnapshotSourceKind::RemoteOriginal)
        );
        assert_eq!(
            playing.source_summary.as_deref(),
            Some(format!("Remote original · {codec}").as_str())
        );
        let signal = playing.signal_summary.expect("signal summary");
        assert!(
            signal.contains("48.0 kHz"),
            "unexpected {codec} signal summary: {signal}"
        );
        assert!(
            (4_900..=5_600).contains(&playing.duration_ms),
            "unexpected decoded {codec} duration: {} ms",
            playing.duration_ms
        );

        let meters = pull_until_position(&core, 220);
        assert_ne!(meters.is_playing, 0);
        assert!(
            meters.peak_left != 0.0 || meters.peak_right != 0.0,
            "expected decoded peaks from streamed {codec}"
        );

        let stream_requests = server
            .stream_request_log
            .lock()
            .expect("stream log")
            .clone();
        assert!(
            stream_requests
                .iter()
                .any(|r| r == &format!("HEAD /rest/stream id={track_id} format=raw range=")),
            "expected {codec} raw HEAD: {stream_requests:?}"
        );
        assert!(
            stream_requests.iter().any(|r| {
                r == &format!(
                    "GET /rest/stream id={track_id} format=raw range=bytes=0-{}",
                    bytes_len - 1
                )
            }),
            "expected bounded raw range GET for {codec}: {stream_requests:?}"
        );

        drop(core);
        let _ = std::fs::remove_dir_all(root);
    }

    let stream_requests = server
        .stream_request_log
        .lock()
        .expect("stream log")
        .clone();
    assert!(
        stream_requests.iter().all(|r| !r.contains("format=mp3")),
        "default original playback must not request transcode: {stream_requests:?}"
    );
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
    assert_eq!(
        recovered.source_kind,
        Some(SnapshotSourceKind::RemoteOriginal)
    );
    let meters = pull_until_position(&core, 120);
    assert_ne!(meters.is_playing, 0);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn remote_original_seek_jumps_playhead_and_keeps_playing() {
    let server = FixtureServer::start();
    let root = temp_root("range_seek");
    let core = open_core(&root);
    let creds = connect_and_sync(&core, &server);

    core.play_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Original,
        1.0,
    )
    .expect("play synced track");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "remote original playing",
    );
    let before = pull_until_position(&core, 150);
    assert!(before.position_ms < 1_000);

    core.seek_ms(2_500);
    wait_until(
        || {
            let meters = read_meters(&core);
            meters.position_ms >= 2_400 && meters.position_ms < 4_000
        },
        "range seek playhead reset",
    );
    let advanced = pull_until_position(&core, 2_700);
    assert!(advanced.position_ms >= 2_700);
    let snap = core.playback_snapshot();
    assert_eq!(snap.seek_kind, SnapshotSeekKind::RangeHttp);
    assert_eq!(snap.phase, SnapshotPlaybackPhase::Playing);
    assert_eq!(snap.error_message, None);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn mp3_transcode_plays_and_seeks_by_restarting_at_time_offset() {
    let server = FixtureServer::start();
    let root = temp_root("transcode_seek");
    let core = open_core(&root);
    let creds = connect_and_sync(&core, &server);

    core.play_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Mp3Transcode {
            max_bitrate_kbps: 128,
        },
        1.0,
    )
    .expect("play transcode track");

    let initial = core.playback_snapshot();
    assert_eq!(initial.current_track_id.as_deref(), Some("tr-01-1"));
    assert_eq!(
        initial.source_kind,
        Some(SnapshotSourceKind::RemoteTranscode)
    );
    assert_eq!(initial.seek_kind, SnapshotSeekKind::TranscodeOffset);
    assert_eq!(initial.phase, SnapshotPlaybackPhase::Buffering);

    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing
                && !snap.is_buffering
                && snap.error_message.is_none()
        },
        "transcode playing",
    );
    let started = pull_until_position(&core, 150);
    assert_ne!(started.is_playing, 0);
    assert!(
        started.peak_left != 0.0 || started.peak_right != 0.0,
        "expected decoded peaks from transcode stream"
    );
    let requests_before = server
        .stream_request_log
        .lock()
        .expect("stream log")
        .clone();
    assert!(
        requests_before
            .iter()
            .any(|r| r == "GET /rest/stream id=tr-01-1 format=mp3 range="),
        "expected initial MP3 transcode GET: {requests_before:?}"
    );
    assert!(
        !requests_before.iter().any(|r| r.contains("timeOffset=")),
        "initial transcode must not use timeOffset: {requests_before:?}"
    );

    core.seek_ms(2_000);
    wait_until(
        || {
            server
                .stream_request_log
                .lock()
                .expect("stream log")
                .iter()
                .any(|r| r == "GET /rest/stream id=tr-01-1 format=mp3 range= timeOffset=2")
        },
        "transcode timeOffset restart request",
    );
    wait_until(
        || {
            let snap = core.playback_snapshot();
            let meters = read_meters(&core);
            snap.phase == SnapshotPlaybackPhase::Playing
                && !snap.is_buffering
                && snap.error_message.is_none()
                && meters.position_ms >= 1_900
                && meters.position_ms < 3_500
        },
        "transcode restarted at offset",
    );
    let advanced = pull_until_position(&core, 2_200);
    assert!(advanced.position_ms >= 2_200);
    let snap = core.playback_snapshot();
    assert_eq!(snap.seek_kind, SnapshotSeekKind::TranscodeOffset);
    assert_eq!(snap.source_kind, Some(SnapshotSourceKind::RemoteTranscode));
    assert_eq!(snap.error_message, None);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn mp3_transcode_without_time_offset_clamps_to_buffered_frontier() {
    let server = FixtureServer::start();
    server.set_transcode_offset_supported(false);
    server.set_stream_chunk_delay_ms(80);
    let root = temp_root("transcode_buffered");
    let core = open_core(&root);
    let creds = connect_and_sync(&core, &server);

    core.play_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Mp3Transcode {
            max_bitrate_kbps: 128,
        },
        1.0,
    )
    .expect("play transcode track");
    assert_eq!(
        core.playback_snapshot().seek_kind,
        SnapshotSeekKind::BufferedOnly
    );

    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing
                && !snap.is_buffering
                && snap.error_message.is_none()
        },
        "transcode buffered-only playing",
    );

    core.seek_ms(4_000);
    wait_until(
        || {
            core.playback_snapshot().seek_kind == SnapshotSeekKind::BufferedOnly
                && read_meters(&core).position_ms >= 100
        },
        "buffered-only seek applied",
    );
    let snap = core.playback_snapshot();
    assert_eq!(snap.seek_kind, SnapshotSeekKind::BufferedOnly);
    assert!(
        snap.max_seekable_ms > 0 && snap.max_seekable_ms < 4_000,
        "expected clamped buffered frontier, got {} ms",
        snap.max_seekable_ms
    );
    let meters = read_meters(&core);
    assert!(
        meters.position_ms <= snap.max_seekable_ms + 150,
        "position {} exceeded clamped frontier {}",
        meters.position_ms,
        snap.max_seekable_ms
    );
    let requests = server
        .stream_request_log
        .lock()
        .expect("stream log")
        .clone();
    assert!(
        !requests.iter().any(|r| r.contains("timeOffset=")),
        "unsupported server must not receive timeOffset: {requests:?}"
    );

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rapid_transcode_seeks_are_coalesced_before_restarting_streams() {
    let server = FixtureServer::start();
    let root = temp_root("transcode_throttle");
    let core = open_core(&root);
    let creds = connect_and_sync(&core, &server);

    core.play_track(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Mp3Transcode {
            max_bitrate_kbps: 128,
        },
        1.0,
    )
    .expect("play transcode track");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "transcode playing before rapid seek",
    );

    core.seek_ms(1_000);
    core.seek_ms(2_000);
    core.seek_ms(3_000);
    wait_until(
        || {
            server
                .stream_request_log
                .lock()
                .expect("stream log")
                .iter()
                .any(|r| r == "GET /rest/stream id=tr-01-1 format=mp3 range= timeOffset=3")
        },
        "trailing coalesced seek request",
    );
    wait_until(
        || {
            let snap = core.playback_snapshot();
            let meters = read_meters(&core);
            snap.phase == SnapshotPlaybackPhase::Playing
                && snap.error_message.is_none()
                && meters.position_ms >= 2_900
        },
        "coalesced trailing seek applied",
    );
    let requests = server
        .stream_request_log
        .lock()
        .expect("stream log")
        .clone();
    let offsets: Vec<&str> = requests
        .iter()
        .filter(|r| r.contains("format=mp3"))
        .filter_map(|r| r.split("timeOffset=").nth(1))
        .collect();
    assert!(
        !offsets.contains(&"2"),
        "superseded intermediate seek must be coalesced: {requests:?}"
    );
    assert!(
        offsets.len() <= 2,
        "rapid seeks should issue at most leading + trailing restart: {requests:?}"
    );

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
