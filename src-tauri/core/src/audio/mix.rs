//! Channel-count mapping: making the track's channels meet the device's (ADR-0005,
//! slice 19f-a).
//!
//! **Why this is separate from `resample`.** The two look like the same kind of
//! thing — both sit between the decoder and the device and both change the shape of
//! a buffer — but they are not. Resampling is arithmetic with one right answer:
//! given an input rate and an output rate, the samples that belong in between are
//! determined by the sampling theorem, and 19e can be judged by "is the signal the
//! same signal". Channel conversion has no such answer. A mono track on a stereo
//! device could be duplicated at unity, halved, or panned; a 5.1 file could lose its
//! centre at −3 dB, or its LFE entirely. Those are *choices about the music*, which
//! is why the engine that knows the track from the device owns them and this module
//! only applies what it is told — never silently, and never by picking the first two
//! channels and moving on.
//!
//! **The policy, and what it costs (measured, not asserted).** Two rules, both
//! about not inventing level:
//!
//! - mono → stereo duplicates the one channel into both, at unity. Not a 0.5 gain:
//!   a mono track on a stereo device must not arrive 6 dB quieter than the same
//!   track in a stereo file, and two identical channels summed by a downstream
//!   matrix back to mono recover it exactly. **Measured level change: 0.00 dB.**
//! - stereo → mono averages the pair, `(L + R) / 2`. Averaging keeps the amplitude
//!   of what the two channels *share* — which is where the perceived level lives,
//!   since a centred vocal or a mono master is identical in both — and loses up to
//!   6 dB of a hard-panned one. **Measured: 0.00 dB for a correlated pair, −6.02 dB
//!   for a signal in one channel only.** The cost is real and stated rather than
//!   tuned away: the alternative (summing at unity, or weighting by 1/√2 to preserve
//!   power) boosts correlated content by 3 dB into the clipper, and an out-of-phase
//!   pair cancels to silence under *any* of them, which is a property of the
//!   material and not of this code.
//!
//! **What it deliberately does not do.** Any channel pair other than 1↔2 is an
//! explicit [`MixError::Unsupported`] naming both counts, because a surround
//! downmix is not arithmetic this module can perform without knowing the layout:
//! which of six channels is the centre, whether the LFE belongs in a music mix, and
//! what to do with a device that wants more channels than the track has are all
//! questions that need `symphonia`'s channel *layout*, not just its count (ticket
//! 53). Truncating 5.1 to its first two channels would be wrong audio delivered
//! confidently, so it is refused instead — and refusing is what lets the engine
//! (19f) decide, including asking the server for a stereo transcode on the mistake
//! that a library actually contains one.
//!
//! Matching counts are a plain copy with no arithmetic at all
//! ([`ChannelMixer::is_passthrough`]) — the common case should not pay for the
//! uncommon one, the same rule `Resampler` follows for matching rates.

/// One stream, mapped from the track's channel count onto the device's.
///
/// Built once per (track, device) pair and reused for the life of the stream. It
/// holds no scratch buffer and allocates nothing per call: the output slice is the
/// caller's, because the engine already owns one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChannelMixer {
    from: usize,
    to: usize,
    mix: Mix,
}

/// The mapping itself, as a closed set rather than a coefficient table.
///
/// A general matrix would invite the rule this module exists to refuse — "average
/// everything, it'll be fine" — and a named variant cannot be reached by accident.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mix {
    /// Same count on both sides: a copy, no arithmetic, bit-exact.
    Identical,
    /// One channel into two: each output channel is the source at unity.
    MonoToStereo,
    /// Two channels into one: their average.
    StereoToMono,
}

/// Why building or running a channel mixer failed.
///
/// Like its siblings [`super::decode::DecodeError`], [`super::source::SourceError`],
/// [`super::output::OutputError`] and [`super::resample::ResampleError`], this is
/// not the app's `AppError`: it is the engine's contract, enforced at the seam
/// rather than reported to a user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MixError {
    /// Zero channels, so a frame has no samples to map.
    ZeroChannels,
    /// The interleaved buffer was not a whole number of frames, so it could not be
    /// split into channels without inventing one. Callers pass whole frames.
    RaggedInput { samples: usize, channels: usize },
    /// No policy for this pair: a surround downmix needs the channel *layout*, so
    /// it is refused rather than guessed (ticket 53).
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
                    "no channel mapping from {from} to {to}: a surround downmix needs the \
                     channel layout, not just the count"
                )
            }
        }
    }
}

impl std::error::Error for MixError {}

impl ChannelMixer {
    /// The mapping that takes `from`-channel frames to `to`-channel frames.
    ///
    /// Errors rather than guessing: see [`MixError::Unsupported`].
    pub fn new(from: usize, to: usize) -> Result<Self, MixError> {
        if from == 0 || to == 0 {
            return Err(MixError::ZeroChannels);
        }
        let mix = if from == to {
            Mix::Identical
        } else {
            match (from, to) {
                (1, 2) => Mix::MonoToStereo,
                (2, 1) => Mix::StereoToMono,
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

    /// Whether this mixer changes anything.
    ///
    /// True when the counts match, in which case [`ChannelMixer::process_into`] is a
    /// straight copy — bit-exact and with no arithmetic — so the engine can skip
    /// calling it at all if it is only forwarding a buffer.
    pub fn is_passthrough(&self) -> bool {
        matches!(self.mix, Mix::Identical)
    }

    /// Map whole `from`-channel frames from `input` onto `to`-channel frames, which
    /// are **appended** to `out`.
    ///
    /// Appending rather than overwriting because the engine fills one buffer per
    /// callback from several sources; pass an empty `out` for a pure conversion.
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
                // Whole frames were checked above, so the remainder is empty.
                let (frames, _) = input.as_chunks::<2>();
                out.reserve(frames.len());
                for frame in frames {
                    out.push((frame[0] + frame[1]) * 0.5);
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

    /// A 440 Hz sine and its measurements: the peak carries the level, so the peak
    /// of the output against the peak of the input is the level change in dB.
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

    /// The level change a conversion applies, in dB. 0.0 means "unchanged".
    fn db(measured: f32, reference: f32) -> f32 {
        20.0 * (measured / reference).log10()
    }

    fn process(mixer: &ChannelMixer, input: &[f32]) -> Vec<f32> {
        let mut out = Vec::new();
        mixer.process_into(input, &mut out).unwrap();
        out
    }

    #[test]
    fn matching_counts_are_a_bit_exact_copy() {
        let stereo = tone();
        let interleaved: Vec<f32> = stereo.iter().flat_map(|&s| [s, -s]).collect();

        let mixer = ChannelMixer::new(2, 2).unwrap();
        assert!(mixer.is_passthrough());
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

        // Measured, not asserted: duplicating at unity leaves the level alone. A
        // 0.5 gain here would read −6.02 dB.
        let measured = db(peak(&out), peak(&mono));
        assert!(measured.abs() < 1e-6, "level changed by {measured} dB");
    }

    #[test]
    fn stereo_to_mono_averages_and_the_level_drop_is_measured() {
        let mono = tone();
        let mixer = ChannelMixer::new(2, 1).unwrap();

        // Correlated: L == R, which is what a centred mix looks like. Averaging
        // recovers the original exactly — (s + s) * 0.5 is s, in binary floating
        // point — so the level is unchanged, and not merely close to unchanged.
        let correlated: Vec<f32> = mono.iter().flat_map(|&s| [s, s]).collect();
        let out = process(&mixer, &correlated);
        assert_eq!(out.len(), mono.len());
        for (frame, &source) in mono.iter().enumerate() {
            assert_eq!(out[frame], source);
        }
        let measured = db(peak(&out), peak(&mono));
        assert!(measured.abs() < 1e-6, "level changed by {measured} dB");

        // Hard-panned: the signal sits in one channel only. The average is half of
        // it, which is −6.02 dB — the documented cost of the rule.
        let panned: Vec<f32> = mono.iter().flat_map(|&s| [s, 0.0]).collect();
        let measured = db(peak(&process(&mixer, &panned)), peak(&mono));
        assert!(
            (measured + 6.0206).abs() < 1e-4,
            "expected −6.02 dB for a hard-panned signal, measured {measured} dB"
        );
    }

    #[test]
    fn an_out_of_phase_pair_cancels_to_silence() {
        // Not a defect to fix: (L + R) / 2 is zero when R is exactly −L, and every
        // variant of the rule does the same. It is pinned so the day someone
        // reports "mono makes this track disappear" the cause is already written
        // down as a property of the material.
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
    fn an_unsupported_pair_names_both_counts() {
        // 5.1 into stereo and stereo into a 5.1 device both need the layout, and a
        // track that is neither mono nor stereo is refused rather than truncated.
        for (from, to) in [(6, 2), (2, 6), (1, 6), (3, 1), (4, 2)] {
            match ChannelMixer::new(from, to) {
                Err(MixError::Unsupported { from: f, to: t }) => {
                    assert_eq!((f, t), (from, to));
                }
                other => panic!("expected {from} -> {to} to be unsupported, got {other:?}"),
            }
        }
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
        for (from, to) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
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
        for (from, to) in [(1, 1), (1, 2), (2, 1), (2, 2)] {
            let mixer = ChannelMixer::new(from, to).unwrap();
            assert!(process(&mixer, &[]).is_empty());
        }
    }

    #[test]
    fn process_into_appends_to_what_is_already_there() {
        // The engine fills one buffer per callback from several sources, so a
        // conversion must not clobber what came before it.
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
