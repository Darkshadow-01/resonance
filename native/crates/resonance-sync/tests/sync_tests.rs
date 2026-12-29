#![allow(clippy::unwrap_used)]

use resonance_domain::QueueState;
use resonance_sync::{ContinuitySnapshot, DeviceHeartbeat, HlcClock, HlcTimestamp};

#[test]
fn hlc_is_monotonic_under_clock_skew() {
    let mut clock = HlcClock::default();
    let t1 = clock.tick(1_000);
    let t2 = clock.tick(900); // Wall clock jumped backwards.
    let remote = HlcTimestamp {
        physical_ms: 1_500,
        logical: 4,
    };
    let t3 = clock.merge(remote, 950);
    assert!(t2 > t1);
    assert!(t3 > remote);
}

#[test]
fn continuity_merge_prefers_higher_hlc_per_slice() {
    let mut q_local = QueueState::default();
    q_local.set_queue(vec!["a".into(), "b".into()], 0);
    let mut local = ContinuitySnapshot {
        queue: q_local,
        queue_hlc: HlcTimestamp {
            physical_ms: 100,
            logical: 0,
        },
        active_device: Some(DeviceHeartbeat {
            device_id: "android-1".into(),
            device_name: "Pixel".into(),
            is_playing: true,
            current_track_id: Some("a".into()),
            position_ms: 5_000,
            hlc: HlcTimestamp {
                physical_ms: 200,
                logical: 0,
            },
        }),
        eq_profiles: Vec::new(),
        output_rules: Vec::new(),
    };

    let mut q_remote = QueueState::default();
    q_remote.set_queue(vec!["x".into(), "y".into()], 1);
    let remote = ContinuitySnapshot {
        queue: q_remote,
        queue_hlc: HlcTimestamp {
            physical_ms: 300,
            logical: 0,
        }, // Newer queue wins.
        active_device: Some(DeviceHeartbeat {
            device_id: "mac-1".into(),
            device_name: "MacBook".into(),
            is_playing: false,
            current_track_id: Some("x".into()),
            position_ms: 1_000,
            hlc: HlcTimestamp {
                physical_ms: 150,
                logical: 0,
            }, // Older heartbeat ignored.
        }),
        eq_profiles: Vec::new(),
        output_rules: Vec::new(),
    };

    assert!(local.merge_remote(remote));
    assert_eq!(local.queue.current_track_id(), Some("y"));
    assert_eq!(local.active_device.unwrap().device_id, "android-1");
}
