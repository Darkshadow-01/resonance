#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(unsafe_code)]

use resonance_ffi::c_abi::{
    resonance_audio_read_meters, resonance_audio_render_f32, ResonanceAudioHandle, ResonanceMeters,
};
use resonance_ffi::snapshots::{LocalTrackInput, SnapshotPlaybackPhase, SnapshotRepeatMode};
use resonance_ffi::ResonanceCore;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.flac")
}

fn wait_until(mut condition: impl FnMut() -> bool, tag: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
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

fn pull(core: &ResonanceCore, chunks: usize) {
    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 960];
    for _ in 0..chunks {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        thread::sleep(Duration::from_millis(2));
    }
}

fn pull_until_position(core: &ResonanceCore, target_ms: u64) -> ResonanceMeters {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        pull(core, 1);
        let meters = read_meters(core);
        if meters.position_ms >= target_ms {
            return meters;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for playback position >= {target_ms} ms (at {} ms)",
            meters.position_ms
        );
    }
}

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_ffi_{tag}_{nanos}"));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn core_constructs_and_serves_versioned_snapshots() {
    let root = temp_root("contract");
    let db = root.join("resonance.sqlite");
    let downloads = root.join("downloads");
    let covers = root.join("covers");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::create_dir_all(&covers).unwrap();

    let core = ResonanceCore::open(
        db.to_string_lossy().into_owned(),
        downloads.to_string_lossy().into_owned(),
        covers.to_string_lossy().into_owned(),
    )
    .expect("open real core");

    let initial = core.versions();
    assert!(initial.library_version >= 1);
    assert!(initial.playback_version >= 1);

    let library = core.library_snapshot();
    assert_eq!(library.version, initial.library_version);
    assert_eq!(library.album_count, 0);

    core.cycle_repeat();
    core.pause();
    let after_pause = core.versions();
    assert_eq!(after_pause.playback_version, initial.playback_version + 2);
    let playback = core.playback_snapshot();
    assert_eq!(playback.version, after_pause.playback_version);
    assert!(!playback.is_playing);
    assert_eq!(playback.repeat_mode, SnapshotRepeatMode::All);

    assert_ne!(core.audio_engine_handle_ptr(), 0);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn local_queue_plays_through_decoder_worker_and_c_abi_with_coherent_snapshots() {
    let root = temp_root("local_playback");
    let db = root.join("resonance.sqlite");
    let downloads = root.join("downloads");
    let covers = root.join("covers");
    std::fs::create_dir_all(&downloads).expect("downloads dir");
    std::fs::create_dir_all(&covers).expect("covers dir");

    let core = ResonanceCore::open(
        db.to_string_lossy().into_owned(),
        downloads.to_string_lossy().into_owned(),
        covers.to_string_lossy().into_owned(),
    )
    .expect("open core");
    let path = fixture_path().to_string_lossy().into_owned();
    let tracks = vec![
        LocalTrackInput {
            track_id: "fixture-1".into(),
            title: "Fixture Tone".into(),
            artist: "Resonance Test Fixture".into(),
            album: "Test Asset".into(),
            cover_art_id: None,
            duration_ms: 5_000,
            path: path.clone(),
            hint_ext: Some("flac".into()),
            replay_gain_linear: 1.0,
        },
        LocalTrackInput {
            track_id: "fixture-2".into(),
            title: "Fixture Tone II".into(),
            artist: "Resonance Test Fixture".into(),
            album: "Test Asset".into(),
            cover_art_id: Some("cover-2".into()),
            duration_ms: 5_000,
            path,
            hint_ext: Some("flac".into()),
            replay_gain_linear: 1.0,
        },
    ];

    core.load_local_queue(tracks, 0).expect("load local queue");

    let loaded = core.playback_snapshot();
    assert_eq!(loaded.current_track_id.as_deref(), Some("fixture-1"));
    assert_eq!(loaded.title.as_deref(), Some("Fixture Tone"));
    assert_eq!(loaded.artist.as_deref(), Some("Resonance Test Fixture"));
    assert_eq!(loaded.album.as_deref(), Some("Test Asset"));
    assert_eq!(loaded.duration_ms, 5_000);
    assert_eq!(loaded.queue.len(), 2);
    assert_eq!(loaded.queue_index, 0);
    assert!(loaded.is_playing);
    assert_eq!(loaded.phase, SnapshotPlaybackPhase::Buffering);

    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "track started",
    );

    let advanced = pull_until_position(&core, 250);
    assert!(advanced.is_playing != 0);
    assert!(advanced.duration_ms >= 4_900);
    let before_pause = advanced.position_ms;

    core.pause();
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Paused && !snap.is_playing
        },
        "paused snapshot",
    );
    thread::sleep(Duration::from_millis(30));
    let paused_at = read_meters(&core).position_ms;
    pull(&core, 20);
    let after_pause_pull = read_meters(&core).position_ms;
    assert!(
        after_pause_pull <= paused_at + 2,
        "position advanced while paused: {paused_at} -> {after_pause_pull}"
    );
    assert!(paused_at >= before_pause);

    core.play();
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && snap.is_playing
        },
        "resumed snapshot",
    );
    let resumed = pull_until_position(&core, paused_at + 120);
    assert!(resumed.position_ms > paused_at);

    core.next_track();
    let next = core.playback_snapshot();
    assert_eq!(next.current_track_id.as_deref(), Some("fixture-2"));
    assert_eq!(next.title.as_deref(), Some("Fixture Tone II"));
    assert_eq!(next.cover_art_id.as_deref(), Some("cover-2"));
    assert_eq!(next.queue_index, 1);
    wait_until(
        || core.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "next track started",
    );
    let next_position = pull_until_position(&core, 120);
    assert!(next_position.duration_ms >= 4_900);

    core.previous_track();
    let previous = core.playback_snapshot();
    assert_eq!(previous.current_track_id.as_deref(), Some("fixture-1"));
    assert_eq!(previous.title.as_deref(), Some("Fixture Tone"));
    assert_eq!(previous.queue_index, 0);
    wait_until(
        || core.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "previous track started",
    );

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn first_pull_after_load_and_seek_does_not_underrun() {
    let root = temp_root("prefill");
    let db = root.join("resonance.sqlite");
    let downloads = root.join("downloads");
    let covers = root.join("covers");
    std::fs::create_dir_all(&downloads).expect("downloads dir");
    std::fs::create_dir_all(&covers).expect("covers dir");
    let core = ResonanceCore::open(
        db.to_string_lossy().into_owned(),
        downloads.to_string_lossy().into_owned(),
        covers.to_string_lossy().into_owned(),
    )
    .expect("open core");
    let track = LocalTrackInput {
        track_id: "fixture-1".into(),
        title: "Fixture Tone".into(),
        artist: "Resonance Test Fixture".into(),
        album: "Test Asset".into(),
        cover_art_id: None,
        duration_ms: 5_000,
        path: fixture_path().to_string_lossy().into_owned(),
        hint_ext: Some("flac".into()),
        replay_gain_linear: 1.0,
    };
    core.load_local_queue(vec![track], 0)
        .expect("load local queue");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "track started",
    );
    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 1024];
    unsafe {
        resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
    }
    let first = read_meters(&core);
    assert_eq!(
        first.underrun_count, 0,
        "first pull after load must not underrun"
    );
    assert!(first.position_ms > 0);

    core.seek_ms(2_000);
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && !snap.is_buffering
        },
        "seek completed",
    );
    unsafe {
        resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
    }
    let after_seek = read_meters(&core);
    assert_eq!(
        after_seek.underrun_count, 0,
        "first pull after seek must not underrun"
    );
    assert!(after_seek.position_ms >= 2_000);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn local_track_stays_playing_until_buffered_pcm_drains_then_ends() {
    let root = temp_root("drain");
    let downloads = root.join("downloads");
    let covers = root.join("covers");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::create_dir_all(&covers).unwrap();
    let core = ResonanceCore::open(
        root.join("resonance.sqlite").to_string_lossy().into_owned(),
        downloads.to_string_lossy().into_owned(),
        covers.to_string_lossy().into_owned(),
    )
    .expect("open core");
    let track = LocalTrackInput {
        track_id: "fixture-1".into(),
        title: "Fixture Tone".into(),
        artist: "Resonance Test Fixture".into(),
        album: "Test Asset".into(),
        cover_art_id: None,
        duration_ms: 5_000,
        path: fixture_path().to_string_lossy().into_owned(),
        hint_ext: Some("flac".into()),
        replay_gain_linear: 1.0,
    };
    core.load_local_queue(vec![track], 0)
        .expect("load local queue");
    wait_until(
        || core.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "track started",
    );
    // The worker decodes the whole short file immediately; it must keep the
    // playing state while buffered PCM is still waiting for the audio callback.
    thread::sleep(Duration::from_millis(300));
    let buffered = core.playback_snapshot();
    assert_eq!(buffered.phase, SnapshotPlaybackPhase::Playing);
    assert!(buffered.is_playing);

    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = vec![0.0_f32; 960];
    let deadline = Instant::now() + Duration::from_secs(8);
    while core.playback_snapshot().phase != SnapshotPlaybackPhase::Ended {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        assert!(
            Instant::now() < deadline,
            "timed out draining buffered PCM from {} ms",
            read_meters(&core).position_ms
        );
        thread::sleep(Duration::from_millis(2));
    }
    assert!(!core.playback_snapshot().is_playing);

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn local_queue_rejects_missing_files_and_out_of_range_start() {
    let root = temp_root("local_errors");
    let downloads = root.join("downloads");
    let covers = root.join("covers");
    std::fs::create_dir_all(&downloads).unwrap();
    std::fs::create_dir_all(&covers).unwrap();
    let core = ResonanceCore::open(
        root.join("resonance.sqlite").to_string_lossy().into_owned(),
        downloads.to_string_lossy().into_owned(),
        covers.to_string_lossy().into_owned(),
    )
    .expect("open core");

    let missing = LocalTrackInput {
        track_id: "missing".into(),
        title: "Missing".into(),
        artist: "Fixture".into(),
        album: "Fixture".into(),
        cover_art_id: None,
        duration_ms: 1_000,
        path: root
            .join("does-not-exist.flac")
            .to_string_lossy()
            .into_owned(),
        hint_ext: None,
        replay_gain_linear: 1.0,
    };
    assert!(core.load_local_queue(vec![missing.clone()], 0).is_err());
    assert!(core.load_local_queue(vec![missing], 2).is_err());
    assert!(core.load_local_queue(Vec::new(), 0).is_err());

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
