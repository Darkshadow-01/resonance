#![allow(clippy::expect_used, clippy::unwrap_used)]

use resonance_domain::*;

#[test]
fn lrc_and_word_tags_binary_search() {
    let raw = "[00:00.00]<00:00.00>Hello <00:00.50>world\n[00:04.25]Second line\n[00:10.00]Third line\n";
    let doc = LyricDocument::parse_lrc(raw);
    assert!(doc.synced);
    assert_eq!(doc.lines.len(), 3);
    assert_eq!(doc.lines[0].words.len(), 2);
    assert_eq!(doc.lines[0].text, "Hello world");
    assert_eq!(doc.active_line_index(0), Some(0));
    assert_eq!(doc.active_line_index(4_249), Some(0));
    assert_eq!(doc.active_line_index(4_250), Some(1));
    assert_eq!(doc.active_line_index(99_000), Some(2));
}

#[test]
fn eq_auto_preamp_and_route_priority() {
    let mut profile = EqProfile::flat();
    profile.enabled = true;
    profile.auto_preamp = true;
    profile.bands[0].gain_db = 6.0;
    profile.bands[1].gain_db = 3.0;
    assert_eq!(profile.effective_preamp_db(), -6.0);

    let route = OutputRouteSignature {
        transport: "bt".into(),
        device_key: "AA:BB:CC".into(),
        display_name: "AirPods Pro".into(),
        max_sample_rate_hz: 48_000,
    };
    let rules = vec![
        OutputRule {
            id: "any".into(),
            transport_pattern: "*".into(),
            device_pattern: "*".into(),
            eq_profile_id: "default".into(),
            replay_gain_mode: None,
            updated_hlc: 100,
        },
        OutputRule {
            id: "bt-default".into(),
            transport_pattern: "bt".into(),
            device_pattern: "*".into(),
            eq_profile_id: "bt-warm".into(),
            replay_gain_mode: None,
            updated_hlc: 10,
        },
        OutputRule {
            id: "exact".into(),
            transport_pattern: "bt".into(),
            device_pattern: "AA:BB:CC".into(),
            eq_profile_id: "airpods-harman".into(),
            replay_gain_mode: Some(ReplayGainMode::Track),
            updated_hlc: 1,
        },
    ];
    let hit = resolve_output_rule(&route, &rules).expect("rule should match");
    assert_eq!(hit.eq_profile_id, "airpods-harman");
}

#[test]
fn replay_gain_prevents_peak_clipping() {
    let meta = ReplayGainMetadata {
        track_gain_db: Some(6.0),
        track_peak: Some(0.95),
        album_gain_db: None,
        album_peak: None,
    };
    let decision = select_replay_gain(ReplayGainMode::Track, &meta, 0.0, true);
    assert!(decision.clipped_prevented);
    assert!(decision.linear_gain * 0.95 <= 1.0001);
}

#[test]
fn seek_capability_plans_all_four_modes() {
    assert_eq!(
        SeekCapability::ExactLocal.plan(12_500, 60_000),
        SeekAction::ExactSample { target_ms: 12_500 }
    );
    assert_eq!(
        SeekCapability::RangeHttp.plan(90_000, 60_000),
        SeekAction::RangeRestart { target_ms: 60_000 }
    );
    assert_eq!(
        SeekCapability::TranscodeOffset.plan(12_900, 60_000),
        SeekAction::TranscodeRestart { target_sec: 12 }
    );
    assert_eq!(
        SeekCapability::BufferedOnly { max_seekable_ms: 8_000 }.plan(25_000, 60_000),
        SeekAction::ClampedBuffered { target_ms: 8_000 }
    );
}
