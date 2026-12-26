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
    assert!((decision.applied_gain_db - 20.0 * decision.linear_gain.log10()).abs() < 0.01);
}

#[test]
fn replay_gain_track_album_off_and_album_fallback() {
    let meta = ReplayGainMetadata {
        track_gain_db: Some(-6.020_6),
        track_peak: Some(0.8),
        album_gain_db: Some(-3.0),
        album_peak: Some(0.95),
    };
    let off = select_replay_gain(ReplayGainMode::Off, &meta, 9.0, true);
    assert!(!off.clipped_prevented);
    assert_eq!(off.linear_gain, 1.0);
    assert_eq!(off.applied_gain_db, 0.0);

    let track = select_replay_gain(ReplayGainMode::Track, &meta, 0.0, true);
    assert!(!track.clipped_prevented);
    assert!((track.linear_gain - 0.5).abs() < 0.001);
    assert!((track.applied_gain_db - -6.020_6).abs() < 0.01);

    let album = select_replay_gain(ReplayGainMode::Album, &meta, 0.0, true);
    assert!(!album.clipped_prevented);
    assert!((album.linear_gain - 10.0_f32.powf(-3.0 / 20.0)).abs() < 0.001);
    assert!((album.applied_gain_db - -3.0).abs() < 0.01);

    let album_fallback = ReplayGainMetadata {
        track_gain_db: Some(-6.020_6),
        track_peak: Some(0.7),
        album_gain_db: None,
        album_peak: None,
    };
    let fallback = select_replay_gain(ReplayGainMode::Album, &album_fallback, 0.0, true);
    assert!((fallback.linear_gain - 0.5).abs() < 0.001);
    assert!((fallback.applied_gain_db - -6.020_6).abs() < 0.01);

    let missing = ReplayGainMetadata {
        track_gain_db: None,
        track_peak: None,
        album_gain_db: None,
        album_peak: None,
    };
    let identity = select_replay_gain(ReplayGainMode::Track, &missing, 0.0, true);
    assert_eq!(identity.linear_gain, 1.0);
    assert_eq!(identity.applied_gain_db, 0.0);
}

#[test]
fn replay_gain_applies_preamp_and_ignores_invalid_tags() {
    let meta = ReplayGainMetadata {
        track_gain_db: Some(-6.020_6),
        track_peak: None,
        album_gain_db: Some(-3.0),
        album_peak: None,
    };
    let preamped = select_replay_gain(ReplayGainMode::Track, &meta, 3.0, true);
    let expected_db = meta.track_gain_db.expect("track gain") + 3.0;
    assert!((preamped.linear_gain - 10.0_f32.powf(expected_db / 20.0)).abs() < 0.001);
    assert!((preamped.applied_gain_db - expected_db).abs() < 0.01);

    for bad_gain in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let invalid = ReplayGainMetadata {
            track_gain_db: Some(bad_gain),
            track_peak: Some(0.5),
            album_gain_db: Some(bad_gain),
            album_peak: Some(0.5),
        };
        let decision = select_replay_gain(ReplayGainMode::Track, &invalid, bad_gain, true);
        assert!(decision.linear_gain.is_finite());
        assert!(decision.applied_gain_db.is_finite());
        assert!((0.0..=4.0).contains(&decision.linear_gain));
    }

    for bad_peak in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        let invalid_peak = ReplayGainMetadata {
            track_gain_db: Some(6.0),
            track_peak: Some(bad_peak),
            album_gain_db: None,
            album_peak: None,
        };
        let decision = select_replay_gain(ReplayGainMode::Track, &invalid_peak, 0.0, true);
        assert!(!decision.clipped_prevented);
        assert!((decision.linear_gain - 10.0_f32.powf(6.0 / 20.0)).abs() < 0.001);
    }

    let extreme = ReplayGainMetadata {
        track_gain_db: Some(60.0),
        track_peak: None,
        album_gain_db: None,
        album_peak: None,
    };
    let clamped = select_replay_gain(ReplayGainMode::Track, &extreme, 0.0, true);
    assert_eq!(clamped.linear_gain, 4.0);
    assert!((clamped.applied_gain_db - 20.0 * 4.0_f32.log10()).abs() < 0.01);
}

fn effective_ids(queue: &QueueState) -> Vec<String> {
    queue
        .effective_order()
        .into_iter()
        .filter_map(|idx| queue.base_ids.get(idx).cloned())
        .collect()
}

#[test]
fn queue_next_previous_and_repeat_modes_cover_boundaries() {
    let mut queue = QueueState::default();
    queue.set_queue(vec!["a".into(), "b".into(), "c".into()], 0);

    assert_eq!(queue.current_track_id(), Some("a"));
    assert_eq!(queue.peek_next_track_id(), Some("b"));
    assert_eq!(queue.advance_next(), Some("b"));
    assert_eq!(queue.advance_next(), Some("c"));
    assert_eq!(queue.peek_next_track_id(), None);
    assert_eq!(queue.advance_next(), None);
    assert_eq!(queue.current_track_id(), Some("c"));

    assert_eq!(queue.step_previous(), Some("b"));
    assert_eq!(queue.step_previous(), Some("a"));
    assert_eq!(queue.step_previous(), Some("a"));

    queue.cycle_repeat();
    assert_eq!(queue.repeat_mode, RepeatMode::All);
    assert_eq!(queue.peek_next_track_id(), Some("b"));
    assert_eq!(queue.advance_next(), Some("b"));
    assert_eq!(queue.step_previous(), Some("a"));
    assert_eq!(queue.step_previous(), Some("c"));

    queue.cycle_repeat();
    assert_eq!(queue.repeat_mode, RepeatMode::One);
    assert_eq!(queue.current_track_id(), Some("c"));
    assert_eq!(queue.peek_next_track_id(), Some("c"));
    assert_eq!(queue.advance_next(), Some("c"));
    assert_eq!(queue.current_track_id(), Some("c"));

    queue.cycle_repeat();
    assert_eq!(queue.repeat_mode, RepeatMode::Off);
}

#[test]
fn queue_shuffle_is_deterministic_and_preserves_active_track() {
    let ids: Vec<String> = (0..8).map(|i| format!("t-{i}")).collect();
    let seed = 0xDEAD_BEEF_CAFE_BABEu64;

    let mut first = QueueState::default();
    first.set_queue(ids.clone(), 2);
    first.toggle_shuffle(seed);
    let order = first.effective_order();
    assert_eq!(order.len(), ids.len());
    assert_eq!(first.current_track_id(), Some("t-2"));
    assert_ne!(effective_ids(&first), ids);

    let mut second = QueueState::default();
    second.set_queue(ids.clone(), 2);
    second.toggle_shuffle(seed);
    assert_eq!(second.effective_order(), order);
    assert_eq!(second.current_track_id(), Some("t-2"));
    assert_eq!(effective_ids(&second), effective_ids(&first));

    let mut walk_a = first.clone();
    let mut walk_b = second.clone();
    for _ in 0..ids.len() {
        assert_eq!(walk_a.current_track_id(), walk_b.current_track_id());
        walk_a.advance_next();
        walk_b.advance_next();
    }

    let active = first.current_track_id().expect("active track").to_string();
    first.toggle_shuffle(seed);
    assert!(!first.shuffle_enabled);
    assert_eq!(first.current_track_id(), Some(active.as_str()));
    assert_eq!(effective_ids(&first), ids);

    let mut other_seed = QueueState::default();
    other_seed.set_queue(ids, 2);
    other_seed.toggle_shuffle(seed + 1);
    assert_ne!(other_seed.effective_order(), order);
}

#[test]
fn queue_remove_and_reorder_use_effective_order_and_keep_current_track() {
    let mut queue = QueueState::default();
    queue.set_queue(
        vec!["a".into(), "b".into(), "c".into(), "d".into()],
        2,
    );
    assert_eq!(queue.current_track_id(), Some("c"));

    assert!(!queue.remove_at(99));
    assert!(queue.remove_at(3));
    assert_eq!(effective_ids(&queue), vec!["a", "b", "c"]);
    assert_eq!(queue.current_track_id(), Some("c"));

    assert!(!queue.move_item(0, 9));
    assert!(queue.move_item(0, 2));
    assert_eq!(effective_ids(&queue), vec!["b", "c", "a"]);
    assert_eq!(queue.current_track_id(), Some("c"));
    assert_eq!(queue.cursor, 1);

    assert!(queue.move_item(2, 0));
    assert_eq!(effective_ids(&queue), vec!["a", "b", "c"]);
    assert_eq!(queue.current_track_id(), Some("c"));
    assert_eq!(queue.cursor, 2);

    // Removing the current track selects the next item, or clamps to the last.
    assert!(queue.remove_at(2));
    assert_eq!(effective_ids(&queue), vec!["a", "b"]);
    assert_eq!(queue.current_track_id(), Some("b"));
    assert!(queue.remove_at(0));
    assert_eq!(effective_ids(&queue), vec!["b"]);
    assert_eq!(queue.current_track_id(), Some("b"));
    assert!(queue.remove_at(0));
    assert!(effective_ids(&queue).is_empty());
    assert_eq!(queue.current_track_id(), None);
    assert_eq!(queue.cursor, 0);
}

#[test]
fn queue_edits_on_shuffled_queue_keep_seeded_order_semantics() {
    let ids: Vec<String> = (0..6).map(|i| format!("s-{i}")).collect();
    let mut queue = QueueState::default();
    queue.set_queue(ids, 0);
    queue.toggle_shuffle(0x1234_5678_9ABC_DEF0);
    let original = effective_ids(&queue);
    let active = queue.current_track_id().expect("active").to_string();

    let remove_at = original
        .iter()
        .position(|id| id != &active)
        .expect("non-current item");
    let removed = original[remove_at].clone();
    assert!(queue.remove_at(remove_at));
    let expected_after_remove: Vec<String> = original
        .into_iter()
        .filter(|id| id != &removed)
        .collect();
    assert_eq!(effective_ids(&queue), expected_after_remove);
    assert_eq!(queue.current_track_id(), Some(active.as_str()));

    let before_move = effective_ids(&queue);
    assert!(queue.move_item(4, 1));
    let mut expected_after_move = before_move.clone();
    let moved = expected_after_move.remove(4);
    expected_after_move.insert(1, moved);
    assert_eq!(effective_ids(&queue), expected_after_move);
    assert_eq!(queue.current_track_id(), Some(active.as_str()));
    let active_pos = expected_after_move
        .iter()
        .position(|id| id == &active)
        .expect("active in order");
    assert_eq!(queue.cursor, active_pos);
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
