#![allow(clippy::expect_used, clippy::unwrap_used)]

use resonance_ffi::snapshots::SnapshotRepeatMode;
use resonance_ffi::ResonanceCore;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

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
