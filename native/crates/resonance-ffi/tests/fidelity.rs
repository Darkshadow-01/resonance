#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(unsafe_code)]

mod common;

use common::{FixtureServer, PASSWORD, SALT, USERNAME};
use resonance_ffi::c_abi::{
    resonance_audio_read_meters, resonance_audio_render_f32, ResonanceAudioHandle, ResonanceMeters,
};
use resonance_ffi::snapshots::{
    LocalTrackInput, SnapshotPlaybackPhase, SnapshotReplayGainMode, SnapshotSyncPhase,
    StreamQuality,
};
use resonance_ffi::ResonanceCore;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_fidelity_{tag}_{nanos}"));
    std::fs::create_dir_all(dir.join("downloads")).expect("downloads");
    std::fs::create_dir_all(dir.join("covers")).expect("covers");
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

fn wait_until(mut condition: impl FnMut() -> bool, tag: &str) {
    let deadline = Instant::now() + Duration::from_secs(8);
    while !condition() {
        assert!(Instant::now() < deadline, "timed out waiting for {tag}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn local_track(id: &str, path: &Path, hint_ext: &str, gain: f32) -> LocalTrackInput {
    LocalTrackInput {
        track_id: id.into(),
        title: "Fixture Tone".into(),
        artist: "Resonance Test Fixture".into(),
        album: "Test Asset".into(),
        cover_art_id: None,
        duration_ms: 5_000,
        path: path.to_string_lossy().into_owned(),
        hint_ext: Some(hint_ext.into()),
        replay_gain_linear: gain,
    }
}

fn pull_until_position(core: &ResonanceCore, target_ms: u64) -> ResonanceMeters {
    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 960];
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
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
            resonance_audio_read_meters(handle as *const ResonanceAudioHandle, &mut meters);
        }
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

fn write_pcm16_wav(path: &Path, sample_rate: u32, channels: u16, frames: usize) {
    let mut data = Vec::with_capacity(frames * usize::from(channels) * 2);
    for frame in 0..frames {
        let sample =
            ((frame as f32 * 440.0 * TAU / sample_rate as f32).sin() * 0.45 * 32767.0) as i16;
        for _ in 0..channels {
            data.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let data_len = data.len() as u32;
    let byte_rate = sample_rate * u32::from(channels) * 2;
    let block_align = channels * 2;
    let mut wav = Vec::with_capacity(44 + data.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&channels.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&block_align.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&data);
    std::fs::write(path, wav).expect("write wav fixture");
}

#[test]
fn opus_fixture_plays_through_core_with_gain_and_bit_direct_summary() {
    let root = temp_root("opus");
    let core = open_core(&root);
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.opus");
    let gain = 10.0_f32.powf(-3.0 / 20.0);
    core.load_local_queue(vec![local_track("opus-1", &fixture, "opus", gain)], 0)
        .expect("load opus queue");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && snap.signal_summary.is_some()
        },
        "opus playback started",
    );
    let snap = core.playback_snapshot();
    assert_eq!(
        snap.signal_summary.as_deref(),
        Some("48.0 kHz (bit-direct) · EQ: flat · RG -3.0 dB")
    );
    assert_eq!(snap.duration_ms, 5_000);
    let meters = pull_until_position(&core, 200);
    assert_eq!(meters.duration_ms, 5_000);
    assert!(meters.peak_left != 0.0 || meters.peak_right != 0.0);
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn rate_mismatched_wav_engages_resampler_and_reports_output_duration() {
    let root = temp_root("resample");
    let core = open_core(&root);
    let wav = root.join("tone-44k.wav");
    write_pcm16_wav(&wav, 44_100, 2, 44_100);
    core.load_local_queue(vec![local_track("wav-1", &wav, "wav", 1.0)], 0)
        .expect("load wav queue");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && snap.signal_summary.is_some()
        },
        "wav playback started",
    );
    let snap = core.playback_snapshot();
    assert_eq!(
        snap.signal_summary.as_deref(),
        Some("44.1 kHz → 48.0 kHz · EQ: flat")
    );
    assert!(
        (snap.duration_ms as i64 - 1_000).abs() <= 20,
        "duration {}",
        snap.duration_ms
    );
    let meters = pull_until_position(&core, 200);
    assert!(
        (meters.duration_ms as i64 - 1_000).abs() <= 20,
        "meters duration {}",
        meters.duration_ms
    );
    assert!(meters.peak_left != 0.0 || meters.peak_right != 0.0);
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn synced_replay_gain_track_and_album_modes_reach_signal_summary() {
    let server = FixtureServer::start();
    let root = temp_root("rg_modes");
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
            break;
        }
        assert!(Instant::now() < deadline, "sync timed out: {snap:?}");
        thread::sleep(Duration::from_millis(20));
    }

    core.play_track_with_replay_gain(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Original,
        SnapshotReplayGainMode::Track,
    )
    .expect("play track mode");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing
                && snap
                    .signal_summary
                    .as_deref()
                    .is_some_and(|s| s.contains("RG -3.0 dB"))
        },
        "track replay gain summary",
    );
    let track = core.playback_snapshot();
    assert_eq!(
        track.signal_summary.as_deref(),
        Some("48.0 kHz (bit-direct) · EQ: flat · RG -3.0 dB")
    );

    core.play_track_with_replay_gain(
        creds.server_id.clone(),
        "tr-01-1".into(),
        StreamQuality::Original,
        SnapshotReplayGainMode::Album,
    )
    .expect("play album mode");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing
                && snap
                    .signal_summary
                    .as_deref()
                    .is_some_and(|s| s.contains("RG -2.5 dB"))
        },
        "album replay gain summary",
    );
    let album = core.playback_snapshot();
    assert_eq!(
        album.signal_summary.as_deref(),
        Some("48.0 kHz (bit-direct) · EQ: flat · RG -2.5 dB")
    );
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
