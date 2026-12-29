#![allow(clippy::expect_used, clippy::unwrap_used)]

use resonance_ffi::snapshots::{SnapshotReplayGainMode, StreamQuality};
use resonance_ffi::{FfiError, ResonanceCore};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

const GIB: u64 = 1024 * 1024 * 1024;

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_prefs_{tag}_{nanos}"));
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

#[test]
fn fresh_core_defaults_match_spec() {
    let root = temp_root("defaults");
    let core = open_core(&root);
    let snapshot = core.library_snapshot();
    assert_eq!(snapshot.stream_quality, StreamQuality::Original);
    assert_eq!(snapshot.replay_gain_mode, SnapshotReplayGainMode::Album);
    assert!(snapshot.wifi_only_downloads);
    assert!(snapshot.require_https);
    assert!(!snapshot.scrobble_enabled);
    assert_eq!(snapshot.download_storage_cap_bytes, 10 * GIB);
    drop(core);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn preferences_update_persist_across_restart_and_validate_cap() {
    let root = temp_root("persist");
    let core = open_core(&root);
    let transcode = StreamQuality::Mp3Transcode {
        max_bitrate_kbps: 192,
    };
    core.set_stream_quality(transcode).expect("set quality");
    core.set_wifi_only_downloads(false)
        .expect("disable wifi only");
    core.set_require_https(false)
        .expect("disable require https");
    core.set_scrobble_enabled(true).expect("enable scrobble");
    let cap = 12 * GIB;
    core.set_download_storage_cap_bytes(cap).expect("set cap");

    let snapshot = core.library_snapshot();
    assert_eq!(snapshot.stream_quality, transcode);
    assert!(!snapshot.wifi_only_downloads);
    assert!(!snapshot.require_https);
    assert!(snapshot.scrobble_enabled);
    assert_eq!(snapshot.download_storage_cap_bytes, cap);

    let invalid = core
        .set_download_storage_cap_bytes(0)
        .expect_err("zero cap must be rejected");
    match invalid {
        FfiError::Failure { code, .. } => assert_eq!(code, "InvalidState"),
    }
    assert_eq!(core.library_snapshot().download_storage_cap_bytes, cap);

    drop(core);
    let reopened = open_core(&root);
    let restored = reopened.library_snapshot();
    assert_eq!(restored.stream_quality, transcode);
    assert!(!restored.wifi_only_downloads);
    assert!(!restored.require_https);
    assert!(restored.scrobble_enabled);
    assert_eq!(restored.download_storage_cap_bytes, cap);
    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn require_https_setting_governs_public_cleartext_policy() {
    let root = temp_root("https_policy");
    let core = open_core(&root);

    let blocked = core
        .connect_server_with_insecure(
            "http://music.example.com".into(),
            "alice".into(),
            "secret".into(),
            "salt".into(),
            true,
        )
        .expect_err("public HTTP must be refused while Require HTTPS is on");
    match blocked {
        FfiError::Failure { detail, .. } => {
            assert!(detail.contains("HTTPS is required for public servers"));
        }
    }

    core.set_require_https(false)
        .expect("disable require https");
    let unacknowledged = core
        .connect_server_with_insecure(
            "http://music.example.com".into(),
            "alice".into(),
            "secret".into(),
            "salt".into(),
            false,
        )
        .expect_err("public cleartext still needs explicit permission");
    match unacknowledged {
        FfiError::Failure { detail, .. } => {
            assert!(detail.contains("cleartext HTTP requires explicit permission"));
        }
    }

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
