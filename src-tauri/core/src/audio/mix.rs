//! Channel-count and channel-layout mapping (ADR-0005, slice 19f-a, ticket 53).
//!
//! **Why this is separate from `resample`.** The two look like the same kind of
//! thing — both sit between the decoder and the device and both change the shape of
//! a buffer — but they are not. Resampling is arithmetic with one right answer:
//! given an input rate and an output rate, the samples that belong in between are
//! determined by the sampling theorem, and 19e can be judged by "is the signal the
//! same signal". Channel conversion has no such answer. A mono track on a stereo
//! device is duplicated at unity; a surround track needs its `symphonia` channel
//! layout (`Channels` bitmask) so ITU-R BS.775-3 coefficients hit the real
//! Centre, LFE, Side, and Rear channels instead of blindly taking channels 0 and 1.
//!
//! **The policy, and what it costs (measured, not asserted).**
//!
//! - mono -> stereo duplicates the one channel into both, at unity (**0.00 dB**).
//! - stereo -> mono averages the pair, `(L + R) / 2` (**0.00 dB** correlated,
//!   **-6.02 dB** hard-panned).
//! - surround (`5.0` / `5.1` / `7.1`) -> stereo uses ITU-R BS.775-3 coefficients
//!   with `symphonia`'s `Channels` bitmask:
//!   - `FRONT_LEFT` / `FRONT_RIGHT`: `1.0` (**0.00 dB**)
//!   - `FRONT_CENTRE`: `1/sqrt(2)` (~**-3.01 dB**) into both L and R
//!   - `REAR_LEFT` / `SIDE_LEFT`: `1/sqrt(2)` (~**-3.01 dB**) into L
//!   - `REAR_RIGHT` / `SIDE_RIGHT`: `1/sqrt(2)` (~**-3.01 dB**) into R
//!   - `LFE1`: `0.0` (dropped per BS.775 music stereo downmix guidance)
//! - stereo -> multichannel (`>2` output channels): copies L/R into the front pair
//!   at unity and silences the remaining surround/LFE channels.
//! - Unmapped layouts (such as height/Atmos channels or >2ch tracks without a
//!   declared layout) return [`MixError::Unsupported`] so the engine can request a
//!   server-side stereo transcode rather than inventing channel routing.

use std::f32::consts::FRAC_1_SQRT_2;

use symphonia::core::audio::Channels;

/// Explicit channel mapping reported to the UI's Signal Path popover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelTransform {
    /// Input and device channel counts match; bit-exact copy.
    Passthrough,
    /// Mono duplicated across L and R at unity.
    MonoToStereo,
    /// Stereo averaged to mono `(L + R) / 2`.
    StereoToMono,
    /// Layout-aware ITU-R BS.775-3 surround -> stereo downmix.
    SurroundDownmix { source_channels: usize },
    /// Stereo mapped to front L/R of a multichannel output device with silent surrounds.
    StereoToMultichannel { device_channels: usize },
}

impl ChannelTransform {
    /// Human-readable transform label for Signal Path, or `None` for passthrough.
    pub fn label(self) -> Option<String> {
        match self {
            ChannelTransform::Passthrough => None,
            ChannelTransform::MonoToStereo => Some("Mono -> Stereo".to_string()),
            ChannelTransform::StereoToMono => Some("Stereo -> Mono".to_string()),
            ChannelTransform::SurroundDownmix { source_channels } => Some(match source_channels {
                5 => "5.0 -> Stereo (BS.775)".to_string(),
                6 => "5.1 -> Stereo (BS.775)".to_string(),
                8 => "7.1 -> Stereo (BS.775)".to_string(),
                n => format!("{n}ch -> Stereo (BS.775)"),
            }),
            ChannelTransform::StereoToMultichannel { device_channels } => {
                Some(format!("Stereo -> {device_channels}ch (L/R)"))
            }
        }
    }
}

/// Speaker channel indices inside an interleaved frame, resolved from a Symphonia
/// [`Channels`] bitmask in ascending WAVEFORMATEXTENSIBLE bit order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SurroundMap {
    fl: usize,
    fr: usize,
    fc: Option<usize>,
    rl: Option<usize>,
    rr: Option<usize>,
    sl: Option<usize>,
    sr: Option<usize>,
    rc: Option<usize>,
}

/// Find the interleaved sample offset of a single-bit speaker `flag` inside `layout`.
///
/// Symphonia orders channel planes strictly in ascending bit order of `Channels`,
/// so the count of lower-order set bits equals the exact plane index.
fn channel_index(layout: Channels, flag: Channels) -> Option<usize> {
    if !layout.contains(flag) {
        return None;
    }
    let lower_mask = flag.bits().saturating_sub(1);
    Some((layout.bits() & lower_mask).count_ones() as usize)
}

impl SurroundMap {
    fn from_layout(layout: Channels, expected_channels: usize) -> Option<Self> {
        if layout.count() != expected_channels {
            return None;
        }
        let supported = Channels::FRONT_LEFT
            | Channels::FRONT_RIGHT
            | Channels::FRONT_CENTRE
            | Channels::LFE1
            | Channels::REAR_LEFT
            | Channels::REAR_RIGHT
            | Channels::REAR_CENTRE
            | Channels::SIDE_LEFT
            | Channels::SIDE_RIGHT;

        // Refuse height, top, or unrecognized speaker layouts rather than guessing.
        if (layout.bits() & !supported.bits()) != 0 {
            return None;
        }

        let fl = channel_index(layout, Channels::FRONT_LEFT)?;
        let fr = channel_index(layout, Channels::FRONT_RIGHT)?;
        Some(Self {
            fl,
            fr,
            fc: channel_index(layout, Channels::FRONT_CENTRE),
            rl: channel_index(layout, Channels::REAR_LEFT),
            rr: channel_index(layout, Channels::REAR_RIGHT),
            sl: channel_index(layout, Channels::SIDE_LEFT),
            sr: channel_index(layout, Channels::SIDE_RIGHT),
            rc: channel_index(layout, Channels::REAR_CENTRE),
        })
    }
}

/// One stream, mapped from the track's channel count (and optional layout) onto
/// the device's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelMixer {
    from: usize,
    to: usize,
    mix: Mix,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mix {
    Identical,
    MonoToStereo,
    StereoToMono,
    SurroundToStereo(SurroundMap),
    StereoToMultichannel,
}

/// Why building or running a channel mixer failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MixError {
    /// Zero channels, so a frame has no samples to map.
    ZeroChannels,
    /// The interleaved buffer was not a whole number of frames.
    RaggedInput { samples: usize, channels: usize },
    /// No policy for this channel pair / layout.
    Unsupported { from: usize, to: usize },
}

impl std::fmt::Display for MixError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MixError::ZeroChannels => write!(f, "cannot map zero channels"),
            MixError::RaggedInput { samples, channels } => {
                write!(
                    f,
                    "{samples} samples is not a whole number of {channels}-channel frames"
                )
            }
            MixError::Unsupported { from, to } => {
                write!(
                    f,
                    "no channel mapping from {from} to {to}: a surround downmix needs a \
                     supported channel layout, not just the count"
                )
            }
        }
    }
}

impl std::error::Error for MixError {}

impl ChannelMixer {
    /// Build a mixer when only channel counts are known (rejects >2ch inputs).
    pub fn new(from: usize, to: usize) -> Result<Self, MixError> {
        Self::with_layout(None, from, to)
    }

    /// Build a mixer using the decoder's Symphonia [`Channels`] layout when available.
    pub fn with_layout(layout: Option<Channels>, from: usize, to: usize) -> Result<Self, MixError> {
        if from == 0 || to == 0 {
            return Err(MixError::ZeroChannels);
        }
        let mix = if from == to {
            Mix::Identical
        } else {
            match (from, to) {
                (1, 2) => Mix::MonoToStereo,
                (2, 1) => Mix::StereoToMono,
                (2, n) if n > 2 => Mix::StereoToMultichannel,
                (n, 2) if n > 2 => {
                    let map = layout
                        .and_then(|channels| SurroundMap::from_layout(channels, n))
                        .ok_or(MixError::Unsupported { from, to })?;
                    Mix::SurroundToStereo(map)
                }
                _ => return Err(MixError::Unsupported { from, to }),
            }
        };
        Ok(Self { from, to, mix })
    }

    /// Channels the input is expected to have.
    pub fn from_channels(&self) -> usize {
        self.from
    }

    /// Channels the output will have, and therefore the width the device runs at.
    pub fn to_channels(&self) -> usize {
        self.to
    }

    /// Semantic description of the mapping performed by this mixer.
    pub fn transform(&self) -> ChannelTransform {
        match self.mix {
            Mix::Identical => ChannelTransform::Passthrough,
            Mix::MonoToStereo => ChannelTransform::MonoToStereo,
            Mix::StereoToMono => ChannelTransform::StereoToMono,
            Mix::SurroundToStereo(_) => ChannelTransform::SurroundDownmix {
                source_channels: self.from,
            },
            Mix::StereoToMultichannel => ChannelTransform::StereoToMultichannel {
                device_channels: self.to,
            },
        }
    }

    /// True when counts match (bit-exact passthrough copy).
    pub fn is_passthrough(&self) -> bool {
        matches!(self.mix, Mix::Identical)
    }

    /// Map whole `from`-channel frames from `input` onto `to`-channel frames, which
    /// are **appended** to `out`.
    pub fn process_into(&self, input: &[f32], out: &mut Vec<f32>) -> Result<(), MixError> {
        if !input.len().is_multiple_of(self.from) {
            return Err(MixError::RaggedInput {
                samples: input.len(),
                channels: self.from,
            });
        }
        match self.mix {
            Mix::Identical => out.extend_from_slice(input),
            Mix::MonoToStereo => {
                out.reserve(input.len() * 2);
                for &sample in input {
                    out.push(sample);
                    out.push(sample);
                }
            }
            Mix::StereoToMono => {
                let (frames, _) = input.as_chunks::<2>();
                out.reserve(frames.len());
                for frame in frames {
                    out.push((frame[0] + frame[1]) * 0.5);
                }
            }
            Mix::StereoToMultichannel => {
                let (frames, _) = input.as_chunks::<2>();
                let extra = self.to - 2;
                out.reserve(frames.len() * self.to);
                for frame in frames {
                    out.push(frame[0]);
                    out.push(frame[1]);
                    out.extend(std::iter::repeat_n(0.0, extra));
                }
            }
            Mix::SurroundToStereo(map) => {
                let frames = input.chunks_exact(self.from);
                out.reserve(frames.len() * 2);
                for frame in frames {
                    let center = map.fc.map_or(0.0, |idx| frame[idx] * FRAC_1_SQRT_2);
                    let rear_center = map.rc.map_or(0.0, |idx| frame[idx] * FRAC_1_SQRT_2);
                    let rear_l = map.rl.map_or(0.0, |idx| frame[idx] * FRAC_1_SQRT_2);
                    let rear_r = map.rr.map_or(0.0, |idx| frame[idx] * FRAC_1_SQRT_2);
                    let side_l = map.sl.map_or(0.0, |idx| frame[idx] * FRAC_1_SQRT_2);
                    let side_r = map.sr.map_or(0.0, |idx| frame[idx] * FRAC_1_SQRT_2);

                    let left = frame[map.fl] + center + rear_center + rear_l + side_l;
                    let right = frame[map.fr] + center + rear_center + rear_r + side_r;
                    out.push(left);
                    out.push(right);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    const TONE_FRAMES: usize = 4_410;
    const TONE_RATE: f64 = 44_100.0;
    const TONE_HZ: f64 = 440.0;
    const TONE_PEAK: f32 = 0.5;

    fn tone() -> Vec<f32> {
        (0..TONE_FRAMES)
            .map(|i| {
                (f64::from(TONE_PEAK)
                    * (2.0 * std::f64::consts::PI * TONE_HZ * i as f64 / TONE_RATE).sin())
                    as f32
            })
            .collect()
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |acc, s| acc.max(s.abs()))
    }

    fn db(measured: f32, reference: f32) -> f32 {
        20.0 * (measured / reference).log10()
    }

    fn process(mixer: &ChannelMixer, input: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        mixer.process_into(input, &mut out).unwrap();
        out
    }

    fn layout_5_1_rear() -> Channels {
        Channels::FRONT_LEFT
            | Channels::FRONT_RIGHT
            | Channels::FRONT_CENTRE
            | Channels::LFE1
            | Channels::REAR_LEFT
            | Channels::REAR_RIGHT
    }

    fn layout_5_1_side() -> Channels {
        Channels::FRONT_LEFT
            | Channels::FRONT_RIGHT
            | Channels::FRONT_CENTRE
            | Channels::LFE1
            | Channels::SIDE_LEFT
            | Channels::SIDE_RIGHT
    }

    fn layout_7_1() -> Channels {
        layout_5_1_rear() | Channels::SIDE_LEFT | Channels::SIDE_RIGHT
    }

    #[test]
    fn matching_counts_are_a_bit_exact_copy() {
        let stereo = tone();
        let interleaved: Vec<f32> = stereo.iter().flat_map(|&s| [s, -s]).collect();

        let mixer = ChannelMixer::new(2, 2).unwrap();
        assert!(mixer.is_passthrough());
        assert_eq!(mixer.transform(), ChannelTransform::Passthrough);
        assert_eq!(mixer.transform().label(), None);
        assert_eq!(process(&mixer, &interleaved), interleaved);

        let mono = ChannelMixer::new(1, 1).unwrap();
        assert!(mono.is_passthrough());
        assert_eq!(process(&mono, &stereo), stereo);
    }

    #[test]
    fn a_passthrough_does_not_reallocate_the_output() {
        let interleaved: Vec<f32> = tone().iter().flat_map(|&s| [s, -s]).collect();
        let mixer = ChannelMixer::new(2, 2).unwrap();

        let mut out = Vec::with_capacity(interleaved.len());
        let capacity = out.capacity();
        mixer.process_into(&interleaved, &mut out).unwrap();
        assert_eq!(out.capacity(), capacity);
    }

    #[test]
    fn mono_to_stereo_duplicates_at_full_level() {
        let mono = tone();
        let mixer = ChannelMixer::new(1, 2).unwrap();
        assert!(!mixer.is_passthrough());

        let out = process(&mixer, &mono);
        assert_eq!(out.len(), mono.len() * 2);
        for (frame, &source) in mono.iter().enumerate() {
            assert_eq!(out[frame * 2], source);
            assert_eq!(out[frame * 2 + 1], source);
        }

        let measured = db(peak(&out), peak(&mono));
        assert!(measured.abs() < 1e-6, "level changed by {measured} dB");
    }

    #[test]
    fn stereo_to_mono_averages_and_the_level_drop_is_measured() {
        let mono = tone();
        let mixer = ChannelMixer::new(2, 1).unwrap();

        let correlated: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
        let out = process(&mixer, &correlated);
        assert_eq!(out.len(), mono.len());
        for (frame, &source) in mono.iter().enumerate() {
            assert_eq!(out[frame], source);
        }
        let measured = db(peak(&out), peak(&mono));
        assert!(measured.abs() < 1e-6, "level changed by {measured} dB");

        let panned: Vec<f32> = mono.iter().flat_map(|&s| [s, 0.0]).collect();
        let measured = db(peak(&process(&mixer, &panned)), peak(&mono));
        assert!(
            (measured + 6.0206).abs() < 1e-4,
            "expected -6.02 dB for a hard-panned signal, measured {measured} dB"
        );
    }

    #[test]
    fn an_out_of_phase_pair_cancels_to_silence() {
        let mono = tone();
        let out_of_phase: Vec<f32> = mono.iter().flat_map(|&s| [s, -s]).collect();
        let out = process(&ChannelMixer::new(2, 1).unwrap(), &out_of_phase);
        assert!(
            peak(&out) < 1e-7,
            "expected cancellation, got {}",
            peak(&out)
        );
    }

    #[test]
    fn the_mixer_reports_the_counts_it_was_built_with() {
        let mixer = ChannelMixer::new(2, 1).unwrap();
        assert_eq!(mixer.from_channels(), 2);
        assert_eq!(mixer.to_channels(), 1);
    }

    #[test]
    fn surround_without_layout_and_unmapped_pairs_are_refused() {
        for (from, to) in [(6, 2), (8, 2), (1, 6), (3, 1), (4, 2)] {
            match ChannelMixer::new(from, to) {
                Err(MixError::Unsupported { from: f, to: t }) => {
                    assert_eq!((f, t), (from, to));
                }
                other => panic!("expected {from} -> {to} to be unsupported, got {other:?}"),
            }
        }
    }

    #[test]
    fn surround_5_1_rear_and_side_downmix_to_stereo_using_bs775_coefficients() {
        for layout in [layout_5_1_rear(), layout_5_1_side()] {
            let mixer = ChannelMixer::with_layout(Some(layout), 6, 2).unwrap();
            assert_eq!(
                mixer.transform(),
                ChannelTransform::SurroundDownmix { source_channels: 6 }
            );
            assert_eq!(
                mixer.transform().label().as_deref(),
                Some("5.1 -> Stereo (BS.775)")
            );

            // Impulse per speaker: [FL, FR, FC, LFE, SL/RL, SR/RR]
            let fl = process(&mixer, &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
            assert_eq!(fl, vec![1.0, 0.0]);

            let fr = process(&mixer, &[0.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
            assert_eq!(fr, vec![0.0, 1.0]);

            let fc = process(&mixer, &[0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
            assert!((fc[0] - FRAC_1_SQRT_2).abs() < 1e-6);
            assert!((fc[1] - FRAC_1_SQRT_2).abs() < 1e-6);
            let fc_db = db(fc[0], 1.0);
            assert!((fc_db + 3.0103).abs() < 1e-3, "FC level {fc_db} dB");

            let lfe = process(&mixer, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
            assert_eq!(lfe, vec![0.0, 0.0]);

            let sur_l = process(&mixer, &[0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
            assert!((sur_l[0] - FRAC_1_SQRT_2).abs() < 1e-6);
            assert_eq!(sur_l[1], 0.0);

            let sur_r = process(&mixer, &[0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
            assert_eq!(sur_r[0], 0.0);
            assert!((sur_r[1] - FRAC_1_SQRT_2).abs() < 1e-6);
        }
    }

    #[test]
    fn surround_7_1_maps_both_rear_and_side_channels() {
        let mixer = ChannelMixer::with_layout(Some(layout_7_1()), 8, 2).unwrap();
        assert_eq!(
            mixer.transform().label().as_deref(),
            Some("7.1 -> Stereo (BS.775)")
        );

        // Bit order in 7.1: FL(0), FR(1), FC(2), LFE(3), RL(4), RR(5), SL(6), SR(7)
        let rear_l = process(&mixer, &[0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0]);
        assert!((rear_l[0] - FRAC_1_SQRT_2).abs() < 1e-6);
        assert_eq!(rear_l[1], 0.0);

        let side_r = process(&mixer, &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        assert_eq!(side_r[0], 0.0);
        assert!((side_r[1] - FRAC_1_SQRT_2).abs() < 1e-6);
    }

    #[test]
    fn unmapped_height_layout_is_refused_rather_than_guessed() {
        let with_top = layout_5_1_rear() | Channels::TOP_FRONT_LEFT | Channels::TOP_FRONT_RIGHT;
        assert_eq!(
            ChannelMixer::with_layout(Some(with_top), 8, 2),
            Err(MixError::Unsupported { from: 8, to: 2 })
        );
    }

    #[test]
    fn stereo_to_multichannel_places_audio_on_front_pair_and_silences_rest() {
        let mixer = ChannelMixer::new(2, 6).unwrap();
        assert_eq!(
            mixer.transform(),
            ChannelTransform::StereoToMultichannel { device_channels: 6 }
        );
        let out = process(&mixer, &[0.5, -0.5, 0.25, -0.25]);
        assert_eq!(
            out,
            vec![0.5, -0.5, 0.0, 0.0, 0.0, 0.0, 0.25, -0.25, 0.0, 0.0, 0.0, 0.0]
        );
    }

    #[test]
    fn zero_channels_are_rejected() {
        assert_eq!(ChannelMixer::new(0, 2), Err(MixError::ZeroChannels));
        assert_eq!(ChannelMixer::new(2, 0), Err(MixError::ZeroChannels));
        assert_eq!(ChannelMixer::new(0, 0), Err(MixError::ZeroChannels));
    }

    #[test]
    fn ragged_input_is_rejected_rather_than_guessed_at() {
        let mixer = ChannelMixer::new(2, 1).unwrap();
        let mut out = Vec::new();
        assert_eq!(
            mixer.process_into(&[0.1, 0.2, 0.3], &mut out),
            Err(MixError::RaggedInput {
                samples: 3,
                channels: 2
            })
        );
    }

    #[test]
    fn the_output_is_a_whole_number_of_frames() {
        let samples = tone();
        for (from, to) in [(1, 1), (1, 2), (2, 1), (2, 2), (2, 6)] {
            let mixer = ChannelMixer::new(from, to).unwrap();
            let input: Vec<f32> = std::iter::repeat_n(&samples[..], from)
                .flatten()
                .copied()
                .collect();
            let out = process(&mixer, &input);
            assert_eq!(out.len() % to, 0, "{from} -> {to} produced {out:?} len");
        }
    }

    #[test]
    fn an_empty_input_produces_no_output() {
        for (from, to) in [(1, 1), (1, 2), (2, 1), (2, 2), (2, 6)] {
            let mixer = ChannelMixer::new(from, to).unwrap();
            assert!(process(&mixer, &[]).is_empty());
        }
    }

    #[test]
    fn process_into_appends_to_what_is_already_there() {
        let mono = tone();
        let mixer = ChannelMixer::new(1, 2).unwrap();
        let mut out = vec![0.25, -0.25];
        mixer.process_into(&mono, &mut out).unwrap();
        assert_eq!(&out[..2], &[0.25, -0.25]);
        assert_eq!(out.len(), 2 + mono.len() * 2);
        assert_eq!(out[2], mono[0]);
        assert_eq!(out[3], mono[0]);
    }
}
