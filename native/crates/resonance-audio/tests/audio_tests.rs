use resonance_audio::{AudioConfig, DspChain, SharedRenderState, SpscPcmRing};
use resonance_domain::EqProfile;
use std::sync::atomic::Ordering;

#[test]
fn spsc_ring_wraps_without_data_loss() {
    let ring = SpscPcmRing::with_capacity(256);
    let cap = ring.capacity();
    let first: Vec<f32> = (0..(cap - 10)).map(|i| i as f32).collect();
    assert_eq!(ring.push_slice(&first), first.len());

    let mut drain = vec![0.0_f32; cap - 20];
    assert_eq!(ring.pop_slice(&mut drain), drain.len());
    assert_eq!(drain[0], 0.0);

    let wrap: Vec<f32> = (0..64).map(|i| 1000.0 + i as f32).collect();
    assert_eq!(ring.push_slice(&wrap), wrap.len());

    let mut tail = vec![0.0_f32; 74];
    assert_eq!(ring.pop_slice(&mut tail), tail.len());
    assert_eq!(tail[10], 1000.0);
    assert_eq!(tail[73], 1063.0);
}

#[test]
fn dsp_limiter_prevents_hard_clipping() {
    let mut dsp = DspChain::new(48_000);
    let mut profile = EqProfile::flat();
    profile.enabled = true;
    profile.auto_preamp = false;
    profile.preamp_db = 12.0;
    dsp.apply_profile(&profile, 2.0);

    let mut buf = vec![0.9_f32; 2048];
    let (pl, pr) = dsp.process_interleaved(&mut buf, 2);
    assert!(dsp.limiter_engaged());
    assert!(pl <= 1.0 && pr <= 1.0);
    assert!(buf.iter().all(|s| s.abs() <= 1.0));
}

#[test]
fn render_underrun_fades_to_zero_without_popping() {
    let cfg = AudioConfig {
        output_sample_rate_hz: 48_000,
        channels: 2,
        pcm_ring_samples: 512,
    };
    let mut state = SharedRenderState::new(&cfg);
    state.metrics.is_playing.store(true, Ordering::Release);
    state.ring.push_slice(&[0.8, 0.8, 0.8, 0.8]);

    let mut out = vec![0.0_f32; 256];
    state.render_interleaved_f32(&mut out);

    assert_eq!(state.metrics.underrun_count.load(Ordering::Relaxed), 1);
    assert!((out[0] - 0.8).abs() < 1e-5);
    // Fade-out must monotonically reach zero rather than snapping from 0.8 -> 0.0.
    assert!(out[4] < 0.8 && out[4] > 0.0);
    assert_eq!(out[254], 0.0);
    assert_eq!(out[255], 0.0);
}
