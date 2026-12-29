#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::chunks_exact_to_as_chunks
)]

use resonance_audio::{
    AudioConfig, DspChain, LocalFileSource, OptionalResampler, SharedRenderState, SpscPcmRing,
    TrackDecoder, LIMITER_CEILING,
};
use resonance_domain::{select_replay_gain, EqProfile, ReplayGainMetadata, ReplayGainMode};
use std::path::PathBuf;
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
    assert!(pl <= LIMITER_CEILING as f32 + 1e-6 && pr <= LIMITER_CEILING as f32 + 1e-6);
    assert!(pl < 1.0 && pr < 1.0);
    assert!(
        buf.iter().all(|s| s.abs() <= LIMITER_CEILING as f32 + 1e-6),
        "limiter output must stay at or below configured ceiling {LIMITER_CEILING}"
    );
}

#[test]
fn render_underrun_fades_to_zero_without_popping() {
    let cfg = AudioConfig {
        output_sample_rate_hz: 48_000,
        channels: 2,
        pcm_ring_samples: 512,
    };
    let state = SharedRenderState::new(&cfg);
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

#[test]
fn resampler_bypasses_only_when_rates_match_or_are_unknown() {
    for (src, dst) in [(48_000, 48_000), (44_100, 44_100), (0, 48_000), (48_000, 0)] {
        let mut resampler = OptionalResampler::new(src, dst, 2).expect("resampler creation");
        assert!(!resampler.is_active(), "{src} -> {dst} must bypass");
        let input = [0.25_f32, -0.5, 0.75, 0.125, -0.25, 0.5];
        let mut out = Vec::new();
        resampler
            .process_interleaved(&input, &mut out)
            .expect("bypass process");
        resampler.flush_interleaved(&mut out).expect("bypass flush");
        assert_eq!(out, input);
    }
}

#[test]
fn resampler_engages_for_rate_mismatch_and_preserves_stream_tail() {
    let mut resampler = OptionalResampler::new(44_100, 48_000, 2).expect("resampler creation");
    assert!(resampler.is_active());
    assert_eq!(resampler.src_rate_hz(), 44_100);
    assert_eq!(resampler.dst_rate_hz(), 48_000);

    let total_frames = 44_100usize;
    let input: Vec<f32> = (0..total_frames)
        .flat_map(|i| {
            let sample = (i as f32 * 440.0 * std::f32::consts::TAU / 44_100.0).sin() * 0.5;
            [sample, sample]
        })
        .collect();
    let mut out = Vec::new();
    resampler
        .process_interleaved(&input, &mut out)
        .expect("resample full stream");
    resampler
        .flush_interleaved(&mut out)
        .expect("flush resampler");

    assert_eq!(out.len() % 2, 0);
    assert_eq!(out.len() / 2, 48_000);
    assert!(out.iter().all(|sample| sample.is_finite()));
    assert!(out.chunks_exact(2).any(|frame| frame[0].abs() > 0.1));
}

#[test]
fn resampler_packet_chunking_does_not_drop_or_shift_audio() {
    let total_frames = 20_000usize;
    let input: Vec<f32> = (0..total_frames)
        .flat_map(|i| {
            let s = (i as f32 * 0.037).sin() * 0.4;
            [s, -s]
        })
        .collect();

    let mut one_shot = OptionalResampler::new(44_100, 48_000, 2).expect("resampler");
    let mut expected = Vec::new();
    one_shot
        .process_interleaved(&input, &mut expected)
        .expect("one shot");
    one_shot
        .flush_interleaved(&mut expected)
        .expect("one flush");

    let mut chunked = OptionalResampler::new(44_100, 48_000, 2).expect("resampler");
    let mut actual = Vec::new();
    let mut cursor = 0usize;
    for chunk_frames in [137usize, 960, 1, 513, 2048, 210] {
        let frames = chunk_frames.min(total_frames - cursor / 2);
        let end = cursor + frames * 2;
        chunked
            .process_interleaved(&input[cursor..end], &mut actual)
            .expect("chunked process");
        cursor = end;
    }
    let tail_frames = total_frames - cursor / 2;
    chunked
        .process_interleaved(&input[cursor..cursor + tail_frames * 2], &mut actual)
        .expect("tail process");
    chunked
        .flush_interleaved(&mut actual)
        .expect("chunked flush");

    assert_eq!(actual.len(), expected.len());
    assert_eq!(actual.len() / 2, (total_frames * 48_000 + 22_050) / 44_100);
    assert!(
        actual
            .iter()
            .zip(expected.iter())
            .all(|(a, b)| (a - b).abs() < 1e-5),
        "chunk boundaries changed resampled output"
    );
}

#[test]
fn eq_profile_changes_smooth_coefficients_without_clicking() {
    let mut dsp = DspChain::new(48_000);
    let mut flat = EqProfile::flat();
    flat.enabled = true;
    dsp.apply_profile(&flat, 1.0);

    let mut warmup = vec![0.5_f32; 4_800 * 2];
    dsp.process_interleaved(&mut warmup, 2);
    let before = warmup[warmup.len() - 2];

    let mut boosted = flat.clone();
    boosted.id = "mid-boost".into();
    boosted.auto_preamp = false;
    boosted.preamp_db = 0.0;
    boosted.bands[2].gain_db = 12.0;
    dsp.apply_profile(&boosted, 1.0);
    let mut first = [0.5_f32; 2];
    dsp.process_interleaved(&mut first, 2);
    assert!(
        (first[0] - before).abs() < 0.01,
        "EQ coefficient jump clicked: {before} -> {}",
        first[0]
    );

    // After smoothing settles, the 910 Hz band actually boosts a matching tone.
    let mut tone = Vec::with_capacity(4_800 * 2);
    for frame in 0..4_800 {
        let sample = (frame as f32 * 910.0 * 2.0 * std::f32::consts::PI / 48_000.0).sin() * 0.05;
        tone.extend_from_slice(&[sample, sample]);
    }
    let _ = dsp.process_interleaved(&mut tone, 2);
    let settled_peak = tone[tone.len() / 2..]
        .iter()
        .map(|sample| sample.abs())
        .fold(0.0_f32, f32::max);
    assert!(
        settled_peak > 0.09,
        "expected > +5 dB boost, peak {settled_peak}"
    );
    assert!(!dsp.limiter_engaged());
}

#[test]
fn replay_gain_track_album_modes_drive_dsp_linear_gain_and_clip_protection() {
    let meta = ReplayGainMetadata {
        track_gain_db: Some(-6.0),
        track_peak: Some(0.9),
        album_gain_db: Some(-3.0),
        album_peak: Some(0.95),
    };
    let track = select_replay_gain(ReplayGainMode::Track, &meta, 0.0, true);
    let album = select_replay_gain(ReplayGainMode::Album, &meta, 0.0, true);
    assert!(track.linear_gain < album.linear_gain);

    let mut flat = EqProfile::flat();
    flat.enabled = false;
    let mut dsp = DspChain::new(48_000);
    dsp.apply_profile(&flat, track.linear_gain);
    let mut buf = vec![0.5_f32; 4800 * 2];
    let _ = dsp.process_interleaved(&mut buf, 2);
    let settled = buf[buf.len() - 2];
    let expected = 0.5 * track.linear_gain;
    assert!(
        (settled - expected).abs() < 0.002,
        "{settled} vs {expected}"
    );
    assert!(!dsp.limiter_engaged());

    let mut loud = ReplayGainMetadata {
        track_gain_db: Some(6.0),
        track_peak: Some(0.95),
        album_gain_db: None,
        album_peak: None,
    };
    let protected = select_replay_gain(ReplayGainMode::Track, &loud, 0.0, true);
    assert!(protected.clipped_prevented);
    assert!(protected.linear_gain * 0.95 <= 1.0001);
    loud.track_peak = Some(f32::NAN);
    let invalid_peak = select_replay_gain(ReplayGainMode::Track, &loud, 0.0, true);
    assert!(!invalid_peak.clipped_prevented);
    assert!(invalid_peak.linear_gain.is_finite());

    dsp.apply_profile(&flat, protected.linear_gain);
    let mut hot = vec![0.95_f32; 4800 * 2];
    let _ = dsp.process_interleaved(&mut hot, 2);
    assert!(dsp.limiter_engaged());
    assert!(hot.iter().all(|sample| sample.abs() <= 1.0));
}

#[test]
fn opus_fixture_decodes_ogg_stream_with_gapless_trim() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tone.opus");
    let source = LocalFileSource::open(&path).expect("open opus fixture");
    let mut decoder =
        TrackDecoder::open(Box::new(source), Some("opus")).expect("open opus decoder");
    assert_eq!(decoder.info.sample_rate_hz, 48_000);
    assert_eq!(decoder.info.channels, 2);
    assert_eq!(decoder.info.duration_frames, Some(240_000));
    assert_eq!(decoder.info.encoder_delay_frames, 312);
    assert_eq!(decoder.info.encoder_padding_frames, 648);

    let mut pcm = Vec::new();
    while decoder.decode_next(&mut pcm).expect("decode opus packet") {}
    assert_eq!(pcm.len(), 240_000 * 2);
    assert!(pcm.iter().all(|sample| sample.is_finite()));
    let peak = pcm
        .iter()
        .map(|sample| sample.abs())
        .fold(0.0_f32, f32::max);
    assert!(peak > 0.02 && peak <= 1.0, "unexpected opus peak {peak}");
    assert!(pcm[..pcm.len() / 4]
        .iter()
        .any(|sample| sample.abs() > 0.01));
}
