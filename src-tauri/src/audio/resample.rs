//! Sample-rate conversion: making the track's rate meet the device's (ADR-0005,
//! slice 19e).
//!
//! **Why this exists.** The device is asked what it wants (19d) rather than told,
//! and what it wants is usually not what the file is. 44.1 kHz files on a 48 kHz
//! output is the ordinary case, and the two rates are usually incommensurate —
//! 44100:48000 is 147:160, not a ratio of small whole numbers — so the samples
//! genuinely have to be recomputed. Without this, the ring (19c) would be filled at
//! a rate the device does not run at, which is either a gap every callback or a
//! pitch shift, and "every serious client plays your library" is exactly the axis
//! this engine is measured on (`docs/competitive/README.md`).
//!
//! **What it does.** Band-limited sinc interpolation (rubato): the input is
//! low-passed to the lower of the two Nyquist limits and resampled at the new rate,
//! so pitch and duration are preserved and nothing above the source's Nyquist
//! aliases down into the audible band. Interleaved `f32` in, interleaved `f32` out,
//! the same layout as [`super::decode`] produces and [`super::output`] consumes.
//!
//! **What it deliberately does not do.** Channel-count conversion. A mono track on
//! a stereo device, or a 5.1 file downmixed to stereo, is a *policy* — a downmix is
//! lossy and a duplication changes level — so it belongs to the engine that knows
//! the track from the device (19f), not to arithmetic this module applies silently.
//! The channel count here is preserved, in to out.
//!
//! **The one thing that is easy to get wrong, and is therefore explicit.** rubato's
//! `SincFixedIn` emits output that is already aligned with the input and already free
//! of its own filter warm-up, but it stops `output_delay()` frames short of the end:
//! the filter needs that much extra input to produce its last samples. So this
//! wrapper trims nothing at the front, and [`Resampler::flush`] fills the tail by
//! feeding zeros, which is what makes the total output `frames * ratio` rather than
//! `frames * ratio - delay`. Getting this backwards — trimming the front, as rubato's
//! README describes for its bulk API — shifts the whole track early by the filter
//! delay: measured at 256 frames, 5.8 ms at 44.1 kHz, on the 1:2 case. And when the
//! rates already match, no filter is built at all ([`Resampler::is_passthrough`]):
//! the samples are bit-exact, with no delay and no resampling distortion, because the
//! common case should not pay for the uncommon one.
//!
//! **For the gapless seam (19f).** [`Resampler::flush`] pads with zeros, which is the
//! right way to end a *stop* but puts the filter's step ring-down at the very end of
//! the stream. A gapless seam must therefore keep feeding the next track's samples
//! through the same converter rather than flushing between tracks.

use rubato::{
    Resampler as _, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

/// Input frames consumed per resampling step.
///
/// rubato's `SincFixedIn` takes exactly this many frames per call, so it is also how
/// much input this wrapper holds back before it can produce anything — the
/// resampler's added latency, ≈ 23 ms at 44.1 kHz. The ring (19c) is what hides
/// that from playback; a smaller chunk trades latency for more per-call overhead and
/// wants a measurement, exactly like 19d's output period (ticket 51).
const CHUNK_FRAMES: usize = 1024;

/// Why building or running a resampler failed.
///
/// Like [`super::decode::DecodeError`], [`super::source::SourceError`] and
/// [`super::output::OutputError`], this is not the app's `AppError`: the two
/// caller-mistake variants are the engine's own bug, and the two `String` variants
/// are rubato's contract, not the audio's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResampleError {
    /// A rate was zero, so there is no ratio to build.
    ZeroRate { input: u32, output: u32 },
    /// Zero channels, so a frame has no samples.
    ZeroChannels,
    /// The interleaved buffer was not a whole number of frames, so it could not be
    /// split into channels without inventing one. Callers pass whole frames.
    RaggedInput { samples: usize, channels: usize },
    /// rubato refused the parameters or the chunk size.
    Construction(String),
    /// rubato refused a buffer mid-stream — a violated buffer contract, not bad audio.
    Process(String),
}

impl std::fmt::Display for ResampleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ResampleError::ZeroRate { input, output } => {
                write!(f, "cannot resample {input} Hz to {output} Hz")
            }
            ResampleError::ZeroChannels => write!(f, "cannot resample zero channels"),
            ResampleError::RaggedInput { samples, channels } => {
                write!(
                    f,
                    "{samples} samples is not a whole number of {channels}-channel frames"
                )
            }
            ResampleError::Construction(reason) => {
                write!(f, "the resampler rejected its parameters: {reason}")
            }
            ResampleError::Process(reason) => write!(f, "resampling failed: {reason}"),
        }
    }
}

impl std::error::Error for ResampleError {}

/// One stream, resampled to the device's rate.
///
/// Built once per (rate, channels) pair and fed in whatever chunk sizes the decoder
/// produces; it holds back the leftover frames itself, so the caller never has to
/// hand it exactly [`CHUNK_FRAMES`]. Not `Send`-hostile — it is meant to live on the
/// decode thread beside the [`super::decode::TrackDecoder`] it is fed from.
pub struct Resampler {
    inner: Inner,
    channels: usize,
    input_rate: u32,
    output_rate: u32,
    ratio: f64,
    /// Whole frames handed to [`Resampler::process`] so far, which is what the
    /// expected output length is computed from.
    frames_in: u64,
    /// Whole frames returned so far.
    frames_out: u64,
    /// Interleaved input that has not yet filled a whole chunk.
    pending: Vec<f32>,
    /// Scratch: one de-interleaved chunk, reused per call so the steady state
    /// allocates nothing but the returned buffer.
    in_buf: Vec<Vec<f32>>,
    /// Scratch: rubato's per-channel output, reused per call.
    out_buf: Vec<Vec<f32>>,
}

enum Inner {
    /// Track rate and device rate agree: no filter, no delay, bit-exact.
    Passthrough,
    Sinc(SincFixedIn<f32>),
}

impl Resampler {
    /// Build a converter from `input_rate` to `output_rate`, preserving `channels`.
    ///
    /// Equal rates return a pass-through converter rather than a ratio-1.0 filter:
    /// bit-exact output, no delay to trim or flush, and no work at all.
    pub fn new(input_rate: u32, output_rate: u32, channels: usize) -> Result<Self, ResampleError> {
        if input_rate == 0 || output_rate == 0 {
            return Err(ResampleError::ZeroRate {
                input: input_rate,
                output: output_rate,
            });
        }
        if channels == 0 {
            return Err(ResampleError::ZeroChannels);
        }

        let ratio = output_rate as f64 / input_rate as f64;

        if input_rate == output_rate {
            return Ok(Self {
                inner: Inner::Passthrough,
                channels,
                input_rate,
                output_rate,
                ratio,
                frames_in: 0,
                frames_out: 0,
                pending: Vec::new(),
                in_buf: Vec::new(),
                out_buf: Vec::new(),
            });
        }

        let sinc = SincFixedIn::<f32>::new(ratio, 1.0, sinc_parameters(), CHUNK_FRAMES, channels)
            .map_err(|err| ResampleError::Construction(err.to_string()))?;
        // Constant for a fixed ratio, which is why the scratch buffers can be sized
        // once here instead of per call.
        let out_frames = sinc.output_frames_next();

        Ok(Self {
            inner: Inner::Sinc(sinc),
            channels,
            input_rate,
            output_rate,
            ratio,
            frames_in: 0,
            frames_out: 0,
            pending: Vec::new(),
            in_buf: vec![vec![0.0; CHUNK_FRAMES]; channels],
            out_buf: vec![vec![0.0; out_frames]; channels],
        })
    }

    /// Resample whole frames of interleaved input, returning the interleaved output
    /// that is ready.
    ///
    /// Output is aligned with input: a frame handed in comes back at the same
    /// position in the stream, which is why nothing is trimmed here. The return value
    /// can be empty, because a chunk shorter than [`CHUNK_FRAMES`] is held back rather
    /// than padded — those held-back frames come out of [`Resampler::flush`] at the
    /// end.
    pub fn process(&mut self, input: &[f32]) -> Result<Vec<f32>, ResampleError> {
        let channels = self.channels;
        if !input.len().is_multiple_of(channels) {
            return Err(ResampleError::RaggedInput {
                samples: input.len(),
                channels,
            });
        }
        self.frames_in += (input.len() / channels) as u64;

        let Inner::Sinc(inner) = &mut self.inner else {
            // Pass-through: every frame in is a frame out, so the bookkeeping stays
            // honest even though nothing is delayed.
            self.frames_out += (input.len() / channels) as u64;
            return Ok(input.to_vec());
        };

        self.pending.extend_from_slice(input);
        // An estimate, not a promise: the output is the same size as the input only
        // when upsampling, and this only saves a reallocation in the common case.
        let mut out = Vec::with_capacity(input.len());
        // Samples of `pending` already consumed; draining once at the end keeps a
        // single large `process` call linear rather than quadratic.
        let mut cursor = 0usize;

        loop {
            let need = inner.input_frames_next();
            if (self.pending.len() - cursor) / channels < need {
                break;
            }
            let block = &self.pending[cursor..cursor + need * channels];
            for (ch, dst) in self.in_buf.iter_mut().enumerate() {
                for (frame, slot) in dst[..need].iter_mut().enumerate() {
                    *slot = block[frame * channels + ch];
                }
            }

            let (consumed, produced) = inner
                .process_into_buffer(&self.in_buf, &mut self.out_buf, None)
                .map_err(|err| ResampleError::Process(err.to_string()))?;
            debug_assert_eq!(consumed, need);

            for frame in 0..produced {
                for channel in self.out_buf.iter() {
                    out.push(channel[frame]);
                }
            }
            cursor += consumed * channels;
        }

        if cursor > 0 {
            self.pending.drain(..cursor);
        }
        self.frames_out += (out.len() / channels) as u64;
        Ok(out)
    }

    /// Push the resampler's tail out at the end of a stream.
    ///
    /// rubato stops `output_delay()` frames short of the end, because its filter
    /// needs that much extra input to produce its last samples — so without this the
    /// resampled stream would be a few milliseconds shorter than the track and the
    /// album seam would have a hole in it. Feeding zeros supplies that missing input.
    /// Returns the remaining output (possibly empty) and leaves the converter
    /// drained: calling it twice yields nothing the second time.
    pub fn flush(&mut self) -> Result<Vec<f32>, ResampleError> {
        let channels = self.channels;

        let Inner::Sinc(inner) = &mut self.inner else {
            return Ok(Vec::new());
        };

        // The stream owes `frames_in * ratio` output frames, rounded up because a
        // partial frame is still a frame.
        let target = (self.frames_in as f64 * self.ratio).ceil() as u64;
        let mut out = Vec::new();
        let mut pending_frames = self.pending.len() / channels;
        let mut cursor = 0usize;

        // Pump whole chunks — the leftover tail first, then zeros — until the
        // frames owed are out. `frames_out` is short of `target` by the leftover
        // tail plus the filter delay, so this runs once or twice, but it is a loop
        // rather than a single call because the shortfall depends on the ratio.
        while self.frames_out + ((out.len() / channels) as u64) < target {
            let need = inner.input_frames_next();
            let take = pending_frames.min(need);
            for (ch, dst) in self.in_buf.iter_mut().enumerate() {
                for (frame, slot) in dst[..take].iter_mut().enumerate() {
                    *slot = self.pending[cursor + frame * channels + ch];
                }
                dst[take..].fill(0.0);
            }
            cursor += take * channels;
            pending_frames -= take;

            let (_, produced) = inner
                .process_into_buffer(&self.in_buf, &mut self.out_buf, None)
                .map_err(|err| ResampleError::Process(err.to_string()))?;
            // A resampler that consumes a chunk and produces nothing would spin this
            // loop forever; rubato does not, and this is the guard against a future
            // version that does.
            if produced == 0 {
                break;
            }
            for frame in 0..produced {
                for channel in self.out_buf.iter() {
                    out.push(channel[frame]);
                }
            }
        }

        self.pending.clear();
        let owed = target.saturating_sub(self.frames_out) as usize;
        out.truncate(owed * channels);
        self.frames_out += (out.len() / channels) as u64;
        Ok(out)
    }

    /// The channel count this converter preserves.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Whether the two rates matched, so no filter was built, no sample is touched
    /// and there is nothing to flush.
    pub fn is_passthrough(&self) -> bool {
        matches!(self.inner, Inner::Passthrough)
    }

    /// The track rate this converter was built for.
    pub fn input_rate(&self) -> u32 {
        self.input_rate
    }

    /// The device rate this converter produces.
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }
}

/// Describes the conversion rather than the filter's internal state: rubato's
/// `SincFixedIn` holds hundreds of taps of history that no log line wants.
impl std::fmt::Debug for Resampler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resampler")
            .field("input_rate", &self.input_rate)
            .field("output_rate", &self.output_rate)
            .field("channels", &self.channels)
            .field("passthrough", &self.is_passthrough())
            .finish_non_exhaustive()
    }
}

/// rubato's recommended high-quality sinc: a 256-tap Blackman-Harris window
/// (squared, for the stopband), cut off just below the lower Nyquist so the
/// transition band does not fold back, and cubic interpolation between the
/// oversampled sinc points.
fn sinc_parameters() -> SincInterpolationParameters {
    SincInterpolationParameters {
        sinc_len: 256,
        f_cutoff: 0.95,
        oversampling_factor: 256,
        interpolation: SincInterpolationType::Cubic,
        window: WindowFunction::BlackmanHarris2,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    /// 44.1 kHz and 48 kHz are exactly 147:160, so a 11025-frame tone (0.25 s at
    /// 44.1 kHz — 110 cycles of a 440 Hz sine) becomes exactly 12000 frames at
    /// 48 kHz. Resampling must keep the cycle count and the peak, and only move the
    /// frame count. A wrong implementation that merely relabelled the rate would
    /// show 120 cycles instead of 110.
    const TONE_FRAMES: usize = 11_025;
    const TONE_RATE: u32 = 44_100;
    const TONE_HZ: f64 = 440.0;
    const TONE_PEAK: f32 = 0.5;
    const TONE_CYCLES: i64 = 110;

    fn tone(frames: usize, rate: u32, hz: f64) -> Vec<f32> {
        (0..frames)
            .map(|i| {
                (f64::from(TONE_PEAK)
                    * (2.0 * std::f64::consts::PI * hz * i as f64 / f64::from(rate)).sin())
                    as f32
            })
            .collect()
    }

    fn peak(buf: &[f32]) -> f32 {
        buf.iter().fold(0.0f32, |max, s| max.max(s.abs()))
    }

    /// Count full cycles by rising edges through `threshold`.
    ///
    /// A plain sign-flip count is useless here: the ring-down at the end of a
    /// stream sits in the numerical noise floor and flips sign every few samples,
    /// which reported 334 crossings for a 110-cycle tone until this was measured.
    fn cycles(buf: &[f32], threshold: f32) -> i64 {
        let mut count = 0;
        let mut high = false;
        for &sample in buf {
            if sample > threshold && !high {
                high = true;
                count += 1;
            } else if sample < -threshold {
                high = false;
            }
        }
        count
    }

    /// Run a whole buffer through a converter in fixed-size blocks, then flush —
    /// the way the engine will drive it.
    fn resample_all(
        input: &[f32],
        channels: usize,
        input_rate: u32,
        output_rate: u32,
        block: usize,
    ) -> Vec<f32> {
        let mut resampler = Resampler::new(input_rate, output_rate, channels).expect("build");
        let mut out = Vec::new();
        for chunk in input.chunks(block * channels) {
            out.extend(resampler.process(chunk).expect("process"));
        }
        out.extend(resampler.flush().expect("flush"));
        out
    }

    #[test]
    fn matching_rates_are_a_bit_exact_passthrough() {
        let audio = tone(TONE_FRAMES, TONE_RATE, TONE_HZ);
        let mut resampler = Resampler::new(TONE_RATE, TONE_RATE, 1).expect("build");

        assert!(resampler.is_passthrough());
        assert_eq!(resampler.process(&audio).expect("process"), audio);
        assert!(resampler.flush().expect("flush").is_empty());
    }

    #[test]
    fn upsampling_moves_the_frame_count_not_the_pitch() {
        let audio = tone(TONE_FRAMES, TONE_RATE, TONE_HZ);
        let out = resample_all(&audio, 1, TONE_RATE, 48_000, CHUNK_FRAMES);

        // 11025 * 160/147 == 12000 exactly.
        assert!(
            (out.len() as i64 - 12_000).abs() <= 2,
            "expected ~12000 frames, got {}",
            out.len()
        );
        assert!(
            (cycles(&out, 0.25) - TONE_CYCLES).abs() <= 1,
            "pitch moved: {} cycles, expected {TONE_CYCLES}",
            cycles(&out, 0.25)
        );
        assert!(
            (peak(&out) - TONE_PEAK).abs() < 0.005,
            "level moved: peak {}",
            peak(&out)
        );
    }

    #[test]
    fn downsampling_moves_the_frame_count_not_the_pitch() {
        let audio = tone(12_000, 48_000, TONE_HZ);
        let out = resample_all(&audio, 1, 48_000, TONE_RATE, CHUNK_FRAMES);

        // 12000 * 147/160 == 11025 exactly.
        assert!(
            (out.len() as i64 - TONE_FRAMES as i64).abs() <= 2,
            "expected ~11025 frames, got {}",
            out.len()
        );
        assert!(
            (cycles(&out, 0.25) - TONE_CYCLES).abs() <= 1,
            "pitch moved: {} cycles, expected {TONE_CYCLES}",
            cycles(&out, 0.25)
        );
        assert!(
            (peak(&out) - TONE_PEAK).abs() < 0.005,
            "level moved: peak {}",
            peak(&out)
        );
    }

    #[test]
    fn a_step_lands_where_it_should() {
        // The bug this exists for: trimming rubato's `output_delay()` off the front,
        // as its bulk-API README describes, shifts the whole stream early by the
        // filter delay. Half a second in must be half a second out.
        for (from, to) in [
            (44_100u32, 88_200u32),
            (44_100, 48_000),
            (48_000, 44_100),
            (44_100, 44_100),
        ] {
            let half = from as usize / 2;
            let input: Vec<f32> = (0..from as usize)
                .map(|i| if i < half { 0.0 } else { 0.25 })
                .collect();
            let out = resample_all(&input, 1, from, to, CHUNK_FRAMES);

            let expected = to / 2;
            let crossing = out
                .iter()
                .position(|s| *s > 0.125)
                .expect("the step never arrived");
            assert!(
                (crossing as i64 - expected as i64).abs() <= 2,
                "{from} -> {to}: the step landed at {crossing}, expected {expected}"
            );
        }
    }

    #[test]
    fn the_output_length_follows_the_ratio() {
        for (from, to, frames) in [
            (44_100u32, 48_000u32, 11_025usize),
            (48_000, 44_100, 12_000),
            (44_100, 88_200, 8_192),
            (22_050, 44_100, 8_000),
        ] {
            let out = resample_all(&vec![0.25f32; frames], 1, from, to, CHUNK_FRAMES);
            let expected = (frames as f64 * f64::from(to) / f64::from(from)).round() as i64;
            assert!(
                (out.len() as i64 - expected).abs() <= 1,
                "{from} -> {to}: {} frames, expected {expected}",
                out.len()
            );
        }
    }

    #[test]
    fn the_output_does_not_depend_on_the_input_chunking() {
        let audio = tone(TONE_FRAMES, TONE_RATE, TONE_HZ);
        let whole = resample_all(&audio, 1, TONE_RATE, 48_000, TONE_FRAMES);
        let one = resample_all(&audio, 1, TONE_RATE, 48_000, 1);
        let odd = resample_all(&audio, 1, TONE_RATE, 48_000, 37);

        assert_eq!(whole.len(), one.len());
        assert_eq!(whole.len(), odd.len());
        for (a, b) in whole.iter().zip(one.iter()) {
            assert!((a - b).abs() < 1e-6, "{a} != {b}");
        }
        for (a, b) in whole.iter().zip(odd.iter()) {
            assert!((a - b).abs() < 1e-6, "{a} != {b}");
        }
    }

    #[test]
    fn a_constant_signal_stays_constant() {
        let audio = vec![0.25f32; 8192];
        let out = resample_all(&audio, 1, TONE_RATE, 88_200, CHUNK_FRAMES);

        assert_eq!(out.len(), 16_384, "8192 frames at 2x is exactly 16384");

        // Both edges are physics rather than error: the first samples lack the input
        // that came before frame 0, so a constant that starts abruptly is at half
        // level for its first sample, and the last `output_delay()` frames are the
        // filter's ring-down as the zero-padding that pushed them out takes over.
        // The interior is the claim — level held, no drift, and (with the step test)
        // no shift.
        for (frame, sample) in out.iter().enumerate().take(out.len() - 512).skip(512) {
            assert!(
                (sample - 0.25).abs() < 0.002,
                "DC drifted to {sample} at frame {frame}"
            );
        }
    }

    #[test]
    fn silence_in_is_silence_out() {
        let out = resample_all(
            &vec![0.0f32; TONE_FRAMES],
            1,
            TONE_RATE,
            48_000,
            CHUNK_FRAMES,
        );
        assert_eq!(peak(&out), 0.0);
    }

    #[test]
    fn the_output_is_finite() {
        let out = resample_all(
            &tone(TONE_FRAMES, TONE_RATE, TONE_HZ),
            1,
            TONE_RATE,
            48_000,
            CHUNK_FRAMES,
        );
        assert!(out.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn channels_stay_in_their_lane() {
        // A 440 Hz tone on the left, silence on the right: nothing may bleed across.
        let frames = TONE_FRAMES;
        let left = tone(frames, TONE_RATE, TONE_HZ);
        let mut interleaved = Vec::with_capacity(frames * 2);
        for sample in &left {
            interleaved.push(*sample);
            interleaved.push(0.0);
        }

        let out = resample_all(&interleaved, 2, TONE_RATE, 48_000, CHUNK_FRAMES);
        assert!(
            out.len().is_multiple_of(2),
            "stereo output is not whole frames"
        );

        let right: Vec<f32> = out.chunks(2).map(|frame| frame[1]).collect();
        let left: Vec<f32> = out.chunks(2).map(|frame| frame[0]).collect();
        assert!(
            (peak(&left) - TONE_PEAK).abs() < 0.005,
            "left peak {}",
            peak(&left)
        );
        assert!(
            peak(&right) < 1e-3,
            "the right channel leaked: {}",
            peak(&right)
        );
    }

    #[test]
    fn flushing_twice_yields_nothing_the_second_time() {
        let audio = tone(TONE_FRAMES, TONE_RATE, TONE_HZ);
        let mut resampler = Resampler::new(TONE_RATE, 48_000, 1).expect("build");
        for chunk in audio.chunks(CHUNK_FRAMES) {
            resampler.process(chunk).expect("process");
        }
        assert!(!resampler.flush().expect("flush").is_empty());
        assert!(resampler.flush().expect("flush again").is_empty());
    }

    #[test]
    fn ragged_input_is_rejected_rather_than_guessed_at() {
        let mut resampler = Resampler::new(TONE_RATE, 48_000, 2).expect("build");
        let err = resampler.process(&[1.0, 2.0, 3.0]).expect_err("ragged");
        assert_eq!(
            err,
            ResampleError::RaggedInput {
                samples: 3,
                channels: 2
            }
        );
    }

    #[test]
    fn impossible_parameters_are_rejected() {
        assert_eq!(
            Resampler::new(0, 48_000, 2).expect_err("zero input rate"),
            ResampleError::ZeroRate {
                input: 0,
                output: 48_000
            }
        );
        assert_eq!(
            Resampler::new(44_100, 0, 2).expect_err("zero output rate"),
            ResampleError::ZeroRate {
                input: 44_100,
                output: 0
            }
        );
        assert_eq!(
            Resampler::new(44_100, 48_000, 0).expect_err("zero channels"),
            ResampleError::ZeroChannels
        );
    }

    #[test]
    fn a_matching_rate_needs_no_filter_and_reports_its_rates() {
        let resampler = Resampler::new(44_100, 44_100, 2).expect("build");
        assert!(resampler.is_passthrough());
        assert_eq!(resampler.channels(), 2);

        let resampler = Resampler::new(44_100, 48_000, 2).expect("build");
        assert!(!resampler.is_passthrough());
        assert_eq!(resampler.input_rate(), 44_100);
        assert_eq!(resampler.output_rate(), 48_000);
    }
}
