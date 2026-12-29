#![allow(clippy::expect_used, clippy::unwrap_used)]
#![allow(unsafe_code)]

use resonance_ffi::snapshots::{
    EqBandSnapshot, EqFilterKindSnapshot, EqModeSnapshot, EqProfileSnapshot, LocalTrackInput,
    OutputRoute, OutputRuleSnapshot, SnapshotPlaybackPhase,
};
use resonance_ffi::ResonanceCore;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

fn temp_root(tag: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("resonance_eq_{tag}_{nanos}"));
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

fn fixture_track() -> LocalTrackInput {
    LocalTrackInput {
        track_id: "fixture-eq".into(),
        title: "Fixture Tone".into(),
        artist: "Resonance Test Fixture".into(),
        album: "Test Asset".into(),
        cover_art_id: None,
        duration_ms: 5_000,
        path: PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/tone.flac")
            .to_string_lossy()
            .into_owned(),
        hint_ext: Some("flac".into()),
        replay_gain_linear: 1.0,
    }
}

fn five_band_profile(id: &str, name: &str) -> EqProfileSnapshot {
    let gains = [3.0_f32, -1.5, 2.0, 0.0, -2.0];
    EqProfileSnapshot {
        id: id.into(),
        name: name.into(),
        mode: EqModeSnapshot::Simple,
        enabled: true,
        auto_preamp: true,
        preamp_db: 0.0,
        bands: [60.0_f32, 230.0, 910.0, 3_600.0, 14_000.0]
            .into_iter()
            .zip(gains)
            .map(|(freq_hz, gain_db)| EqBandSnapshot {
                enabled: true,
                kind: EqFilterKindSnapshot::Peaking,
                freq_hz,
                gain_db,
                q: 1.0,
            })
            .collect(),
        updated_hlc: 100,
    }
}

fn route(transport: &str, device_key: &str) -> OutputRoute {
    OutputRoute {
        transport: transport.into(),
        device_key: device_key.into(),
        display_name: "Fixture Output".into(),
        max_sample_rate_hz: 48_000,
    }
}

#[test]
fn eq_profiles_and_rules_persist_reload_and_switch_live_on_route_change() {
    let root = temp_root("persist_route");
    let core = open_core(&root);

    let warm = five_band_profile("warm", "Warm");
    core.save_eq_profile(warm.clone())
        .expect("save warm profile");
    let bright = five_band_profile("bright", "Bright");
    core.save_eq_profile(bright.clone())
        .expect("save bright profile");

    let bt_default = OutputRuleSnapshot {
        id: "bt-default".into(),
        transport_pattern: "bt".into(),
        device_pattern: "*".into(),
        eq_profile_id: "warm".into(),
        replay_gain_mode: None,
        updated_hlc: 200,
    };
    let bt_exact = OutputRuleSnapshot {
        id: "bt-exact".into(),
        transport_pattern: "bt".into(),
        device_pattern: "AA:BB:CC".into(),
        eq_profile_id: "bright".into(),
        replay_gain_mode: None,
        updated_hlc: 150,
    };
    core.save_output_rule(bt_default.clone())
        .expect("save default rule");
    core.save_output_rule(bt_exact.clone())
        .expect("save exact rule");

    let library = core.library_snapshot();
    assert!(library.eq_profiles.iter().any(|p| p.id == "warm"));
    assert!(library.eq_profiles.iter().any(|p| p.id == "bright"));
    assert!(library.output_rules.iter().any(|r| r.id == "bt-default"));

    core.update_output_route(route("speaker", "default"));
    assert_eq!(core.playback_snapshot().active_eq_profile_id, "flat");

    core.update_output_route(route("bt", "AA:BB:CC"));
    let resolved = core.playback_snapshot();
    assert_eq!(resolved.active_eq_profile_id, "bright");
    assert_eq!(
        resolved
            .active_output_route
            .as_ref()
            .map(|r| r.device_key.as_str()),
        Some("AA:BB:CC")
    );

    core.update_output_route(route("bt", "11:22:33"));
    assert_eq!(core.playback_snapshot().active_eq_profile_id, "warm");

    // Live EQ change updates the signal summary without restarting the track.
    core.load_local_queue(vec![fixture_track()], 0)
        .expect("load fixture queue");
    wait_until(
        || {
            let snap = core.playback_snapshot();
            snap.phase == SnapshotPlaybackPhase::Playing
                && snap
                    .signal_summary
                    .as_deref()
                    .is_some_and(|s| s.contains("EQ: warm"))
        },
        "warm profile signal summary",
    );
    core.update_output_route(route("wired", "wired-default"));
    assert_eq!(core.playback_snapshot().active_eq_profile_id, "flat");
    wait_until(
        || {
            core.playback_snapshot()
                .signal_summary
                .as_deref()
                .is_some_and(|s| s.contains("EQ: flat"))
        },
        "live signal summary switch to flat",
    );

    drop(core);

    let reopened = open_core(&root);
    let library = reopened.library_snapshot();
    let warm_loaded = library
        .eq_profiles
        .iter()
        .find(|p| p.id == "warm")
        .expect("warm persisted");
    assert_eq!(warm_loaded.bands.len(), 5);
    assert_eq!(warm_loaded.bands[0].gain_db, 3.0);
    assert!(warm_loaded.enabled);
    assert!(library.output_rules.iter().any(|r| r.id == "bt-exact"));

    reopened.update_output_route(route("bt", "AA:BB:CC"));
    assert_eq!(reopened.playback_snapshot().active_eq_profile_id, "bright");
    reopened.update_output_route(route("bt", "11:22:33"));
    assert_eq!(reopened.playback_snapshot().active_eq_profile_id, "warm");

    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn default_flat_profile_can_back_an_output_rule_before_any_edit() {
    let root = temp_root("flat_rule");
    let core = open_core(&root);
    core.save_output_rule(OutputRuleSnapshot {
        id: "speaker-flat".into(),
        transport_pattern: "speaker".into(),
        device_pattern: "*".into(),
        eq_profile_id: "flat".into(),
        replay_gain_mode: None,
        updated_hlc: 10,
    })
    .expect("flat profile must exist for rule FK");
    core.update_output_route(route("speaker", "speaker-default"));
    assert_eq!(core.playback_snapshot().active_eq_profile_id, "flat");

    drop(core);
    let reopened = open_core(&root);
    assert!(reopened
        .library_snapshot()
        .output_rules
        .iter()
        .any(|rule| rule.id == "speaker-flat"));
    drop(reopened);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn save_eq_profile_rejects_invalid_input() {
    let root = temp_root("invalid");
    let core = open_core(&root);
    let mut bad = five_band_profile("", "Bad");
    assert!(core.save_eq_profile(bad.clone()).is_err());

    bad.id = "bad".into();
    bad.bands[0].gain_db = f32::NAN;
    assert!(core.save_eq_profile(bad).is_err());

    drop(core);
    let _ = std::fs::remove_dir_all(root);
}
