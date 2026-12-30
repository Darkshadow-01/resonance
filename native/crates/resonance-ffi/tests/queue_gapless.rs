#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(unsafe_code)]

use resonance_ffi::c_abi::{
    resonance_audio_read_meters, resonance_audio_render_f32, ResonanceAudioHandle, ResonanceMeters,
};
use resonance_ffi::snapshots::{LocalTrackInput, SnapshotPlaybackPhase, SnapshotRepeatMode};
use resonance_ffi::ResonanceCore;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn fixture_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.flac")
}

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_queue_{tag}_{nanos}"));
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

fn track(id: &str, title: &str, album: &str) -> LocalTrackInput {
    LocalTrackInput {
        track_id: id.into(),
        title: title.into(),
        artist: "Resonance Test Fixture".into(),
        album: album.into(),
        cover_art_id: Some(format!("cover-{id}")),
        duration_ms: 5_000,
        path: fixture_path().to_string_lossy().into_owned(),
        hint_ext: Some("flac".into()),
        replay_gain_linear: 1.0,
    }
}

fn queue_ids(core: &ResonanceCore) -> Vec<String> {
    core.playback_snapshot()
        .queue
        .into_iter()
        .map(|item| item.id)
        .collect()
}

fn wait_until(mut condition: impl FnMut() -> bool, tag: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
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

#[test]
fn queue_controls_mutate_effective_order_and_persist_across_reopen() {
    let root = temp_root("controls");
    let core = open_core(&root);
    let tracks = vec![
        track("a", "Track A", "Album One"),
        track("b", "Track B", "Album One"),
        track("c", "Track C", "Album Two"),
        track("d", "Track D", "Album Two"),
    ];
    core.load_local_queue(tracks, 1).expect("load queue");

    let initial = core.playback_snapshot();
    assert_eq!(queue_ids(&core), vec!["a", "b", "c", "d"]);
    assert_eq!(initial.current_track_id.as_deref(), Some("b"));
    assert_eq!(initial.queue_index, 1);

    core.cycle_repeat();
    assert_eq!(
        core.playback_snapshot().repeat_mode,
        SnapshotRepeatMode::All
    );
    core.cycle_repeat();
    assert_eq!(
        core.playback_snapshot().repeat_mode,
        SnapshotRepeatMode::One
    );

    core.toggle_shuffle(0xDEAD_BEEF_CAFE_BABE);
    let shuffled = core.playback_snapshot();
    assert!(shuffled.shuffle_enabled);
    assert_eq!(shuffled.current_track_id.as_deref(), Some("b"));
    let b_position = queue_ids(&core)
        .iter()
        .position(|id| id == "b")
        .expect("current in shuffled order");
    assert_eq!(shuffled.queue_index as usize, b_position);

    core.toggle_shuffle(0xDEAD_BEEF_CAFE_BABE);
    assert_eq!(queue_ids(&core), vec!["a", "b", "c", "d"]);
    assert_eq!(core.playback_snapshot().queue_index, 1);

    core.remove_queue_index(3).expect("remove d");
    assert_eq!(queue_ids(&core), vec!["a", "b", "c"]);
    assert_eq!(
        core.playback_snapshot().current_track_id.as_deref(),
        Some("b")
    );

    core.move_queue_item(2, 0).expect("move c to front");
    assert_eq!(queue_ids(&core), vec!["c", "a", "b"]);
    let moved = core.playback_snapshot();
    assert_eq!(moved.current_track_id.as_deref(), Some("b"));
    assert_eq!(moved.queue_index, 2);

    core.remove_queue_index(2).expect("remove current b");
    let after_remove_current = core.playback_snapshot();
    assert_eq!(queue_ids(&core), vec!["c", "a"]);
    assert_eq!(after_remove_current.current_track_id.as_deref(), Some("a"));
    assert_eq!(after_remove_current.queue_index, 1);

    assert!(core.remove_queue_index(9).is_err());
    assert!(core.move_queue_item(0, 9).is_err());

    drop(core);
    let reopened = open_core(&root);
    let restored = reopened.playback_snapshot();
    assert_eq!(queue_ids(&reopened), vec!["c", "a"]);
    assert_eq!(restored.current_track_id.as_deref(), Some("a"));
    assert_eq!(restored.title.as_deref(), Some("Track A"));
    assert_eq!(restored.queue_index, 1);
    assert_eq!(restored.repeat_mode, SnapshotRepeatMode::One);
    assert!(!restored.shuffle_enabled);
    assert!(!restored.is_playing);
    assert_eq!(restored.phase, SnapshotPlaybackPhase::Paused);

    // Restored queue is immediately playable without reloading it.
    reopened.play();
    wait_until(
        || reopened.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "restored track starts",
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    let handle = reopened.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 960];
    while read_meters(&reopened).position_ms < 80 {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        assert!(
            Instant::now() < deadline,
            "restored track position did not advance"
        );
        thread::sleep(Duration::from_millis(5));
    }

    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn shuffle_seed_persists_and_reproduces_same_order_across_cores() {
    let root = temp_root("shuffle_persist");
    let core = open_core(&root);
    let tracks: Vec<LocalTrackInput> = (0..8)
        .map(|i| track(&format!("t{i}"), &format!("Track {i}"), "Album"))
        .collect();
    core.load_local_queue(tracks.clone(), 2).expect("load");
    let seed = 0x0123_4567_89AB_CDEFu64;
    core.toggle_shuffle(seed);
    let expected_order = queue_ids(&core);
    let expected_snapshot = core.playback_snapshot();
    assert!(expected_snapshot.shuffle_enabled);
    assert_eq!(expected_snapshot.current_track_id.as_deref(), Some("t2"));
    let expected_index = expected_snapshot.queue_index;
    drop(core);

    let reopened = open_core(&root);
    let restored = reopened.playback_snapshot();
    assert!(restored.shuffle_enabled);
    assert_eq!(queue_ids(&reopened), expected_order);
    assert_eq!(restored.current_track_id.as_deref(), Some("t2"));
    assert_eq!(restored.queue_index, expected_index);
    drop(reopened);

    let other_root = temp_root("shuffle_determinism");
    let other = open_core(&other_root);
    other.load_local_queue(tracks, 2).expect("load other");
    other.toggle_shuffle(seed);
    assert_eq!(queue_ids(&other), expected_order);
    assert_eq!(other.playback_snapshot().queue_index, expected_index);
    drop(other);

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(other_root);
}

#[test]
fn gapless_auto_advances_across_album_boundary_without_underrun_then_ends() {
    let root = temp_root("gapless");
    let core = open_core(&root);
    core.load_local_queue(
        vec![
            track("al1-1", "Album One Track One", "Album One"),
            track("al2-1", "Album Two Track One", "Album Two"),
        ],
        0,
    )
    .expect("load queue");

    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing && snap.is_playing
        },
        "first track playing",
    );
    wait_until(
        || read_meters(&core).buffered_ms >= 4_500,
        "first track buffered",
    );
    assert_eq!(read_meters(&core).underrun_count, 0);

    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 960];
    let deadline = Instant::now() + Duration::from_secs(12);
    while core.playback_snapshot().current_track_id.as_deref() != Some("al2-1") {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        let snap = core.playback_snapshot();
        assert_eq!(snap.current_track_id.as_deref(), Some("al1-1"));
        assert_ne!(snap.phase, SnapshotPlaybackPhase::Ended);
        assert!(
            Instant::now() < deadline,
            "timed out crossing album boundary"
        );
        thread::sleep(Duration::from_millis(2));
    }
    let crossed = core.playback_snapshot();
    assert_eq!(crossed.current_track_id.as_deref(), Some("al2-1"));
    assert_eq!(crossed.album.as_deref(), Some("Album Two"));
    assert_eq!(crossed.queue_index, 1);
    assert_eq!(crossed.phase, SnapshotPlaybackPhase::Playing);
    assert!(crossed.is_playing);
    assert_eq!(
        read_meters(&core).underrun_count,
        0,
        "gapless transition must not underrun"
    );

    // Second track continues from reset playhead and drains cleanly to Ended.
    let deadline = Instant::now() + Duration::from_secs(12);
    while core.playback_snapshot().phase != SnapshotPlaybackPhase::Ended {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        assert!(
            Instant::now() < deadline,
            "timed out draining queue end at {} ms",
            read_meters(&core).position_ms
        );
        thread::sleep(Duration::from_millis(2));
    }
    let ended = core.playback_snapshot();
    assert!(!ended.is_playing);
    assert_eq!(ended.current_track_id.as_deref(), Some("al2-1"));
    assert_eq!(
        read_meters(&core).underrun_count,
        0,
        "buffered playback must not underrun"
    );

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn repeat_one_replays_same_track_and_repeat_all_wraps_queue() {
    let root = temp_root("repeat");
    let core = open_core(&root);
    core.load_local_queue(
        vec![
            track("r1", "Repeat One", "Album R"),
            track("r2", "Repeat Two", "Album R"),
        ],
        0,
    )
    .expect("load");
    core.cycle_repeat(); // Off -> All
    core.cycle_repeat(); // All -> One
    assert_eq!(
        core.playback_snapshot().repeat_mode,
        SnapshotRepeatMode::One
    );
    wait_until(
        || core.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "repeat-one track playing",
    );
    wait_until(
        || read_meters(&core).buffered_ms >= 4_500,
        "repeat-one buffered",
    );
    let before_version = core.playback_snapshot().version;

    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 960];
    let deadline = Instant::now() + Duration::from_secs(8);
    while core.playback_snapshot().version <= before_version {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        assert!(Instant::now() < deadline, "repeat-one did not loop");
        thread::sleep(Duration::from_millis(2));
    }
    let looped = core.playback_snapshot();
    assert_eq!(looped.current_track_id.as_deref(), Some("r1"));
    assert_eq!(looped.queue_index, 0);
    assert_eq!(looped.phase, SnapshotPlaybackPhase::Playing);
    assert!(looped.is_playing);
    assert_eq!(read_meters(&core).underrun_count, 0);
    drop(core);

    // Repeat-all wraps from the last track back to the first.
    let root_all = temp_root("repeat_all");
    let all = open_core(&root_all);
    all.load_local_queue(
        vec![
            track("w1", "Wrap One", "Album W"),
            track("w2", "Wrap Two", "Album W"),
        ],
        0,
    )
    .expect("load");
    all.cycle_repeat(); // Off -> All
    wait_until(
        || all.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "repeat-all playing",
    );
    wait_until(
        || read_meters(&all).buffered_ms >= 4_500,
        "repeat-all buffered",
    );
    let handle = all.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut saw_w2 = false;
    while all.playback_snapshot().current_track_id.as_deref() != Some("w1")
        || all.playback_snapshot().queue_index != 0
        || !saw_w2
    {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        let snap = all.playback_snapshot();
        if snap.current_track_id.as_deref() == Some("w2") && snap.queue_index == 1 {
            saw_w2 = true;
        }
        if saw_w2 && snap.current_track_id.as_deref() == Some("w1") && snap.queue_index == 0 {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "repeat-all did not wrap (current={:?} idx={})",
            snap.current_track_id,
            snap.queue_index
        );
        thread::sleep(Duration::from_millis(2));
    }
    let wrapped = all.playback_snapshot();
    assert_eq!(wrapped.phase, SnapshotPlaybackPhase::Playing);
    assert!(wrapped.is_playing);
    assert_eq!(read_meters(&all).underrun_count, 0);
    drop(all);

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(root_all);
}

#[test]
fn queue_edit_and_skip_while_preload_pending_never_promote_stale_track() {
    let root = temp_root("edit_race");
    let core = open_core(&root);
    core.load_local_queue(
        vec![
            track("e1", "Edit One", "Album E"),
            track("e2", "Edit Two", "Album E"),
            track("e3", "Edit Three", "Album E"),
        ],
        0,
    )
    .expect("load");
    wait_until(
        || core.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "edit race playing",
    );
    wait_until(
        || read_meters(&core).buffered_ms >= 4_500,
        "edit race buffered",
    );
    let handle = core.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let mut pcm = [0.0_f32; 960];
    let warm_deadline = Instant::now() + Duration::from_secs(10);
    while read_meters(&core).position_ms < 4_100 || read_meters(&core).buffered_ms < 5_500 {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        assert!(
            Instant::now() < warm_deadline,
            "timed out waiting for preloaded successor to buffer"
        );
        // Pull near realtime so the decode thread can keep the ring topped up
        // without relying on a full pre-start buffer.
        thread::sleep(Duration::from_millis(10));
    }

    // Remove the successor after it has been decoded into the ring but before the boundary.
    core.remove_queue_index(1).expect("remove preloaded next");
    assert_eq!(queue_ids(&core), vec!["e1", "e3"]);
    wait_until(
        || core.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "reloaded after queue edit",
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    while core.playback_snapshot().current_track_id.as_deref() != Some("e3") {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        assert_eq!(
            core.playback_snapshot().current_track_id.as_deref(),
            Some("e1"),
            "removed preloaded track must never become current"
        );
        assert!(Instant::now() < deadline, "timed out after queue edit");
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(core.playback_snapshot().queue_index, 1);
    assert_eq!(read_meters(&core).underrun_count, 0);
    drop(core);

    // Skip while a preload is pending: the new current's successor must be preloaded.
    let root_skip = temp_root("skip_race");
    let skip = open_core(&root_skip);
    skip.load_local_queue(
        vec![
            track("s1", "Skip One", "Album S"),
            track("s2", "Skip Two", "Album S"),
            track("s3", "Skip Three", "Album S"),
        ],
        0,
    )
    .expect("load");
    wait_until(
        || skip.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "skip race playing",
    );
    wait_until(
        || read_meters(&skip).buffered_ms >= 4_500,
        "skip race buffered",
    );
    skip.next_track();
    assert_eq!(
        skip.playback_snapshot().current_track_id.as_deref(),
        Some("s2")
    );
    assert_eq!(skip.playback_snapshot().queue_index, 1);
    wait_until(
        || skip.playback_snapshot().phase == SnapshotPlaybackPhase::Playing,
        "skip playing s2",
    );
    wait_until(
        || read_meters(&skip).buffered_ms >= 4_500,
        "skip buffers s2",
    );
    let handle = skip.audio_engine_handle_ptr() as *mut ResonanceAudioHandle;
    let deadline = Instant::now() + Duration::from_secs(10);
    while skip.playback_snapshot().current_track_id.as_deref() != Some("s3") {
        unsafe {
            resonance_audio_render_f32(handle, pcm.as_mut_ptr(), pcm.len());
        }
        assert_eq!(
            skip.playback_snapshot().current_track_id.as_deref(),
            Some("s2"),
            "stale preload must not replace skipped track"
        );
        assert!(Instant::now() < deadline, "timed out advancing after skip");
        thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(skip.playback_snapshot().queue_index, 2);
    assert_eq!(read_meters(&skip).underrun_count, 0);
    drop(skip);

    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::remove_dir_all(root_skip);
}
