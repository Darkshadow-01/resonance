//! Pure DSP for the native audio core — the three things a webview `<audio>`
//! element could never do (ADR-0005).
//!
//! - **10-band graphic EQ** (31 Hz–16 kHz, ±12 dB) — RBJ peaking biquads.
//! - **ReplayGain** — track/album gain plus preamp, with the peak-based clip
//!   prevention the spec defines.
//! - **Equal-power crossfade** (1–12 s), and **the gapless rule** that says when
//!   a crossfade is the wrong answer: never between consecutive album tracks,
//!   never on a skip, never on a stream.
//!
//! Everything here is synchronous arithmetic over `f32`: no I/O, no device, no
//! allocation in the sample path, no `unsafe` (the crate forbids it). The whole
//! module is therefore testable on any machine, including a headless CI box.
//!
//! **Measurement, not vibes.** Each filter can be asked what it does to a signal:
//! [`Biquad::magnitude_db_at`] returns the gain it applies at any frequency, and
//! the tests assert *that* — the EQ is verified by its measured frequency
//! response and by RMS before/after, not by the fact that it compiles.

use serde::{Deserialize, Serialize};
use std::f32::consts::{FRAC_PI_2, PI};

/// The ten graphic-EQ centre frequencies in Hz, spaced to cover the audible band
/// the way hardware sliders do — roughly a fifth apart at the bottom and an
/// octave apart at the top.
pub const EQ_BANDS_HZ: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1_000.0, 2_000.0, 4_000.0, 8_000.0, 16_000.0,
];

/// Gain range of every band, matching the reference set's ±12 dB.
pub const EQ_MAX_GAIN_DB: f32 = 12.0;

/// Default Q. `1.0` is roughly an octave wide per band, which is what makes ten
/// sliders behave like a graphic EQ: adjacent bands overlap and sum instead of
/// leaving notches between them.
pub const EQ_DEFAULT_Q: f32 = 1.0;

/// Shortest crossfade worth calling one.
pub const MIN_CROSSFADE_SECONDS: f32 = 1.0;
/// Longest crossfade we allow — past this it stops being a transition.
pub const MAX_CROSSFADE_SECONDS: f32 = 12.0;
/// What a fresh install crossfades for.
pub const DEFAULT_CROSSFADE_SECONDS: f32 = 5.0;

/// Gains at or below this (in dB) are treated as zero, so a bypassed band is a
/// true pass-through rather than a filter that happens to be almost flat.
const ZERO_GAIN_EPSILON: f32 = 1e-6;

fn is_zero_gain(gain_db: f32) -> bool {
    gain_db.abs() < ZERO_GAIN_EPSILON
}

/// A direct-form-I biquad, normalised so `a0 == 1`.
///
/// Direct Form I rather than transposed DF-II is deliberate: ten bands cascade
/// per channel, and with coefficients this small the state is trivially
/// resettable and the arithmetic is easy to check against the cookbook by eye.
/// The two extra state words per band do not matter at ten bands × two channels.
#[derive(Debug, Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    /// A peaking filter from the RBJ audio-EQ-cookbook, normalised by `a0`.
    pub fn peaking(sample_rate: f32, freq_hz: f32, q: f32, gain_db: f32) -> Self {
        let a = 10f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq_hz / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        Self {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: a1 / a0,
            a2: a2 / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    /// `H(z) == 1` — bit-for-bit transparent.
    ///
    /// The peaking maths already yields an exact pass-through at `gain_db == 0`
    /// (its feed-forward and feed-back terms become identical), but spelling the
    /// bypass out keeps a flat band free *and* makes the identity a property of
    /// this function rather than something the reader has to re-derive.
    pub fn pass_through() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    /// Filter one sample.
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }

    /// Clear the filter's memory. A seek or a track change must call this, or the
    /// previous position's samples ring on into the new one.
    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }

    /// The gain in dB this filter applies at `freq_hz`.
    ///
    /// This is the measurement the tests read: `|H(e^{jw})|²` from the standard
    /// biquad magnitude expression, returned in dB so it can be compared directly
    /// with the gain the band was asked for.
    ///
    /// Evaluated in f64 on purpose. At 31 Hz against a 44.1 kHz rate the
    /// numerator and denominator here are differences of terms of order 10 that
    /// resolve to order 1e-5 — about five digits of cancellation. f32 loses its
    /// remaining two and reports −6 dB for a +12 dB band; f64 keeps ten.
    pub fn magnitude_db_at(&self, sample_rate: f32, freq_hz: f32) -> f32 {
        let (b0, b1, b2) = (f64::from(self.b0), f64::from(self.b1), f64::from(self.b2));
        let (a1, a2) = (f64::from(self.a1), f64::from(self.a2));

        let w = 2.0 * std::f64::consts::PI * f64::from(freq_hz) / f64::from(sample_rate);
        let cos_w = w.cos();
        let cos_2w = (2.0 * w).cos();

        let num = b0 * b0
            + b1 * b1
            + b2 * b2
            + 2.0 * (b0 * b1 + b1 * b2) * cos_w
            + 2.0 * b0 * b2 * cos_2w;
        let den = 1.0 + a1 * a1 + a2 * a2 + 2.0 * (a1 + a1 * a2) * cos_w + 2.0 * a2 * cos_2w;

        (10.0 * (num / den).max(f64::MIN_POSITIVE).log10()) as f32
    }
}

/// A ten-band graphic EQ, with per-channel filter state.
///
/// `channels` is a runtime value because the same struct serves stereo on desktop
/// and whatever AAudio hands us on Android. State is one flat vector, so
/// processing a frame allocates nothing.
#[derive(Debug, Clone)]
pub struct Eq {
    sample_rate: f32,
    q: f32,
    channels: usize,
    gains_db: [f32; EQ_BANDS_HZ.len()],
    states: Vec<Biquad>,
}

impl Eq {
    /// A flat EQ (every band at 0 dB) for `channels` interleaved channels.
    pub fn new(sample_rate: f32, channels: usize) -> Self {
        let mut eq = Self {
            sample_rate,
            q: EQ_DEFAULT_Q,
            channels: channels.max(1),
            gains_db: [0.0; EQ_BANDS_HZ.len()],
            states: Vec::new(),
        };
        eq.rebuild();
        eq
    }

    /// The gain currently set on `band`, or 0 dB for an out-of-range index.
    pub fn gain_db(&self, band: usize) -> f32 {
        self.gains_db.get(band).copied().unwrap_or(0.0)
    }

    /// The current ten band gains, in [`EQ_BANDS_HZ`] order — for persisting a
    /// preset or drawing the sliders.
    pub fn gains_db(&self) -> [f32; EQ_BANDS_HZ.len()] {
        self.gains_db
    }

    /// True when every band is at 0 dB — the engine can then skip the EQ stage
    /// entirely rather than run ten transparent filters per sample.
    pub fn is_flat(&self) -> bool {
        self.gains_db.iter().all(|gain| is_zero_gain(*gain))
    }

    /// Set one band's gain in dB.
    ///
    /// An out-of-range band index is ignored rather than panicking, and the gain
    /// is clamped to ±[`EQ_MAX_GAIN_DB`], so neither a UI that cannot produce a
    /// bad value nor a persisted preset that can is able to hurt the audio path.
    pub fn set_gain_db(&mut self, band: usize, gain_db: f32) {
        if band >= EQ_BANDS_HZ.len() {
            return;
        }
        let clamped = clamp_gain_db(gain_db);
        if (self.gains_db[band] - clamped).abs() < ZERO_GAIN_EPSILON {
            // Nothing to do — and, more to the point, no reason to reset the
            // filter state and click.
            return;
        }
        self.gains_db[band] = clamped;
        self.rebuild();
    }

    /// Apply a whole preset at once. A short slice leaves the remaining bands
    /// alone; a long one is truncated. Bands beyond the ten are not a thing.
    pub fn set_all_gains_db(&mut self, gains_db: &[f32]) {
        for (band, gain) in gains_db.iter().take(EQ_BANDS_HZ.len()).enumerate() {
            self.gains_db[band] = clamp_gain_db(*gain);
        }
        self.rebuild();
    }

    /// Forget all filter memory (seek, track change, device change).
    pub fn reset(&mut self) {
        for filter in &mut self.states {
            filter.reset();
        }
    }

    /// Filter a **block** of interleaved samples in place.
    ///
    /// The shape a real caller has: a device buffer, not a frame. Frames are walked
    /// in order so each channel's filter state advances exactly once per frame. A
    /// trailing partial frame — fewer samples than the configured channel count —
    /// is left **untouched** rather than half-filtered, because a frame is the unit
    /// the filter state is defined on and half of one would advance two channels'
    /// states with one channel's worth of input.
    pub fn process_interleaved(&mut self, samples: &mut [f32]) {
        let channels = self.channels.max(1);
        let whole = samples.len() - samples.len() % channels;
        for frame in samples[..whole].chunks_exact_mut(channels) {
            self.process_frame(frame);
        }
    }

    /// Filter one interleaved frame in place. A frame shorter than the configured
    /// channel count is processed as far as it goes; a longer one is left alone
    /// past the last configured channel.
    pub fn process_frame(&mut self, frame: &mut [f32]) {
        let bands = EQ_BANDS_HZ.len();
        for (channel, sample) in frame.iter_mut().enumerate() {
            let Some(states) = self.states.get_mut(channel * bands..(channel + 1) * bands) else {
                break;
            };
            let mut value = *sample;
            for filter in states.iter_mut() {
                value = filter.process(value);
            }
            *sample = value;
        }
    }

    fn rebuild(&mut self) {
        let bands = EQ_BANDS_HZ.len();
        self.states.clear();
        self.states.reserve(bands * self.channels);
        for _ in 0..self.channels {
            for (band, freq_hz) in EQ_BANDS_HZ.iter().enumerate() {
                let gain_db = self.gains_db[band];
                self.states.push(if is_zero_gain(gain_db) {
                    Biquad::pass_through()
                } else {
                    Biquad::peaking(self.sample_rate, *freq_hz, self.q, gain_db)
                });
            }
        }
    }
}

/// Clamp a requested band gain to the supported range. `NaN` becomes flat.
pub fn clamp_gain_db(gain_db: f32) -> f32 {
    if gain_db.is_nan() {
        return 0.0;
    }
    gain_db.clamp(-EQ_MAX_GAIN_DB, EQ_MAX_GAIN_DB)
}

/// dB → linear amplitude (`10^(dB/20)`).
pub fn gain_to_linear(gain_db: f32) -> f32 {
    10f32.powf(gain_db / 20.0)
}

/// The ReplayGain decision for one track, resolved to one linear multiplier.
///
/// The *tags* come from the server (Navidrome stores them); this type only does
/// the arithmetic the spec defines on top of them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReplayGainSettings {
    /// The track tag, or the album tag when album mode is on, in dB.
    pub gain_db: f32,
    /// The listener's preamp, applied on top of the tag, in dB.
    pub preamp_db: f32,
    /// The track's sample peak as a linear amplitude, when the server supplied
    /// one. Without it, clip prevention is a no-op rather than a guess.
    pub peak: Option<f32>,
    /// Scale the gain back so `peak * gain <= 1.0` (ReplayGain 1.0 clip
    /// prevention).
    pub prevent_clip: bool,
}

impl ReplayGainSettings {
    /// No tags, no preamp, nothing changed — the identity, and the default.
    pub const NONE: Self = Self {
        gain_db: 0.0,
        preamp_db: 0.0,
        peak: None,
        prevent_clip: false,
    };

    /// The multiplier to apply to every sample of the track.
    pub fn linear_gain(&self) -> f32 {
        let mut gain = gain_to_linear(self.gain_db + self.preamp_db);
        if self.prevent_clip {
            if let Some(peak) = self.peak {
                // `peak * gain <= 1.0`  ⟺  `gain <= 1 / peak`. A peak at or below
                // zero carries no information, so it cannot constrain anything.
                if peak > 0.0 {
                    let ceiling = 1.0 / peak;
                    if gain > ceiling {
                        gain = ceiling;
                    }
                }
            }
        }
        gain
    }

    /// The same multiplier expressed in dB — for an honest readout in the UI
    /// ("ReplayGain +3.2 dB", or the value after clip prevention pulled it back).
    pub fn resolved_db(&self) -> f32 {
        20.0 * self.linear_gain().log10()
    }
}

/// Which ReplayGain tags a track is normalised with.
///
/// The *preference* is the listener's; the *rule* — which tag the mode picks,
/// and what happens when the tags are missing — is here, because it is the
/// same rule for every shell and a rule that lives in two places is a rule
/// that drifts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReplayGainMode {
    /// No ReplayGain: every track plays at the level it was mastered at.
    Off,
    /// The track's own tags.
    #[default]
    Track,
    /// The album's tags, falling back to the track's when the album has none.
    Album,
}

/// The ReplayGain tags a server may supply for a track.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct ReplayGainTags {
    /// The track's gain, in dB.
    pub track_gain: Option<f64>,
    /// The album's gain, in dB.
    pub album_gain: Option<f64>,
    /// The track's sample peak, as a linear amplitude.
    pub track_peak: Option<f64>,
    /// The album's sample peak, as a linear amplitude.
    pub album_peak: Option<f64>,
}

impl ReplayGainTags {
    /// Nothing known: no gain, no peak.
    pub const NONE: Self = Self {
        track_gain: None,
        album_gain: None,
        track_peak: None,
        album_peak: None,
    };
}

/// The tag pair the mode selects, before anything is turned into a multiplier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectedGain {
    /// The gain to apply, in dB.
    pub gain_db: f32,
    /// The peak that constrains a boost, or `None` when the tags carry none.
    pub peak: Option<f32>,
}

/// The rule: which tag the mode picks, and what a missing tag means.
///
/// **Album mode falls back to the track's tags** — an album with no gain is
/// not a reason to play the track unnormalised. **A gain that is not a finite
/// number is no gain**: a server sending `NaN` must not produce a silent
/// track. **A peak at or below zero is no peak**: it carries no information,
/// and treating it as one would clamp the gain to nothing.
pub fn select_gain(mode: ReplayGainMode, tags: &ReplayGainTags) -> Option<SelectedGain> {
    if mode == ReplayGainMode::Off {
        return None;
    }
    let use_album = mode == ReplayGainMode::Album;
    let gain_db = if use_album {
        tags.album_gain.or(tags.track_gain)
    } else {
        tags.track_gain
    };
    let gain_db = gain_db.filter(|gain| gain.is_finite())? as f32;

    let peak = if use_album {
        tags.album_peak.or(tags.track_peak)
    } else {
        tags.track_peak
    };
    let peak = peak
        .filter(|peak| peak.is_finite() && *peak > 0.0)
        .map(|peak| peak as f32);

    Some(SelectedGain { gain_db, peak })
}

impl ReplayGainSettings {
    /// The settings the engine should apply for a track's tags.
    ///
    /// Clip prevention is **on** whenever there is a gain: the element path
    /// always peak-clamped, so turning it off here would be a behaviour
    /// regression dressed as a default. With no tags at all this is the
    /// identity — the same thing the engine multiplies by when nothing is
    /// known.
    pub fn for_tags(mode: ReplayGainMode, tags: &ReplayGainTags) -> Self {
        match select_gain(mode, tags) {
            None => Self::NONE,
            Some(selected) => Self {
                gain_db: selected.gain_db,
                preamp_db: 0.0,
                peak: selected.peak,
                prevent_clip: true,
            },
        }
    }
}

/// The ReplayGain decision for a track, in the shape a shell needs.
///
/// The engine takes dB and a peak; an HTML element takes a multiplier. The
/// **selection** — which tag — is the rule, and it is the core's; the two
/// consumers differ only in the arithmetic, which is why they cannot disagree
/// about which tag was used.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReplayGainDecision {
    /// The gain to apply, in dB.
    pub gain_db: f32,
    /// The listener's preamp, on top of the tag, in dB.
    pub preamp_db: f32,
    /// The peak that constrains a boost, when the tags carry one.
    pub peak: Option<f32>,
    /// Whether the gain is scaled back so `peak * gain <= 1`.
    pub prevent_clip: bool,
    /// The multiplier the gain resolves to, peak-clamped.
    ///
    /// An element that can only reach volume 1.0 takes `min(1, this)`; the
    /// engine applies it as it is, so a quiet track can still be normalised
    /// **up**.
    pub linear_gain: f64,
}

impl ReplayGainDecision {
    /// The decision for a track's tags, in the given mode.
    pub fn for_tags(mode: ReplayGainMode, tags: &ReplayGainTags) -> Self {
        let settings = ReplayGainSettings::for_tags(mode, tags);
        Self {
            gain_db: settings.gain_db,
            preamp_db: settings.preamp_db,
            peak: settings.peak,
            prevent_clip: settings.prevent_clip,
            linear_gain: f64::from(settings.linear_gain()),
        }
    }
}

/// Clamp a requested crossfade length into the supported range.
///
/// `0.0` means "off" and is preserved — that is how a caller says *no crossfade*.
/// Any positive value is pulled into `[MIN, MAX]` rather than rejected, so a
/// migrated preset asking for a 30-second fade becomes a legal 12-second one
/// instead of silence. `NaN` is treated as off, not as a panic.
pub fn clamp_crossfade_seconds(seconds: f32) -> f32 {
    if seconds.is_nan() || seconds <= 0.0 {
        return 0.0;
    }
    seconds.clamp(MIN_CROSSFADE_SECONDS, MAX_CROSSFADE_SECONDS)
}

/// An equal-power crossfade envelope.
///
/// Equal-power (cos/sin) rather than linear: the sum of two half-amplitude linear
/// fades is `1/√2` in power terms, so a linear crossfade audibly dips in the
/// middle. `cos² + sin² == 1` holds the power constant, which is what a crossfade
/// is supposed to sound like.
#[derive(Debug, Clone, Copy)]
pub struct Crossfade {
    total_samples: u64,
    position: u64,
}

impl Crossfade {
    /// A fade of `seconds` (clamped to `[MIN, MAX]`) at `sample_rate`.
    pub fn new(seconds: f32, sample_rate: f32) -> Self {
        let seconds = clamp_crossfade_seconds(seconds);
        let total_samples = (seconds * sample_rate).round().max(1.0) as u64;
        Self {
            total_samples,
            position: 0,
        }
    }

    /// How many samples the fade lasts.
    pub fn total_samples(&self) -> u64 {
        self.total_samples
    }

    /// How many samples have elapsed.
    pub fn position(&self) -> u64 {
        self.position
    }

    /// True once the fade has consumed its whole length.
    pub fn is_done(&self) -> bool {
        self.position >= self.total_samples
    }

    /// `(outgoing, incoming)` gain for the current position. Equal power:
    /// `outgoing² + incoming² == 1`, starting at fully-outgoing and ending at
    /// fully-incoming.
    pub fn gains(&self) -> (f32, f32) {
        let progress = (self.position as f32 / self.total_samples as f32).clamp(0.0, 1.0);
        let angle = progress * FRAC_PI_2;
        (angle.cos(), angle.sin())
    }

    /// Move one sample forward, saturating at the end of the fade so `position`
    /// never runs past `total_samples` and a caller that keeps ticking simply
    /// stays at "fully incoming".
    pub fn advance(&mut self) {
        if self.position < self.total_samples {
            self.position += 1;
        }
    }

    /// Re-scale elapsed and total sample counts when the output sample rate changes mid-fade.
    pub fn retarget_sample_rate(&mut self, old_rate: u32, new_rate: u32) {
        if old_rate == 0 || new_rate == 0 || old_rate == new_rate {
            return;
        }
        let ratio = f64::from(new_rate) / f64::from(old_rate);
        let new_total = ((self.total_samples as f64) * ratio).round().max(1.0) as u64;
        let new_pos = ((self.position as f64) * ratio).round() as u64;
        self.total_samples = new_total;
        self.position = new_pos.min(new_total);
    }
}

/// Why the player is moving from one track to the next.
///
/// The engine cannot infer this: only the caller knows whether an album is
/// advancing or a finger hit "next". It is an argument, not a guess.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionReason {
    /// The next track is the next one *in album order* on the same album.
    AlbumContiguous,
    /// A normal advance across an album, playlist or queue boundary.
    Boundary,
    /// The listener pressed next/previous, or picked a track directly.
    UserSkip,
    /// A stream with no known end (radio, a live transcode).
    Stream,
}

/// How two tracks should be joined.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transition {
    /// Butt them together with no gap and no fade — a continuous performance.
    Gapless,
    /// Blend the tail of one into the head of the next.
    Crossfade,
    /// Straight cut.
    HardCut,
}

/// The inputs to [`plan_transition`].
#[derive(Debug, Clone, Copy)]
pub struct TransitionRequest {
    pub reason: TransitionReason,
    /// The listener's gapless setting.
    pub gapless: bool,
    /// The requested crossfade length in seconds; `0.0` means off.
    pub crossfade_seconds: f32,
}

/// Decide how to join two tracks. This is the single place the gapless rule
/// lives (ADR-0005):
///
/// - **A stream is never faded** — there is no end to fade out of.
/// - **A skip is never faded** — it is a decision, not a transition; fading it
///   makes the UI feel laggy and is the most common complaint about crossfade
///   implementations.
/// - **Consecutive album tracks are never faded** — they are one performance, and
///   fading between them is editing the album. With gapless off the answer is
///   still not a crossfade: a hard cut is honest, a fade is not.
/// - Everything else crossfades, if and only if the listener asked for one.
pub fn plan_transition(request: TransitionRequest) -> Transition {
    match request.reason {
        TransitionReason::Stream | TransitionReason::UserSkip => Transition::HardCut,
        TransitionReason::AlbumContiguous => {
            if request.gapless {
                Transition::Gapless
            } else {
                Transition::HardCut
            }
        }
        TransitionReason::Boundary => {
            if request.crossfade_seconds > 0.0 {
                Transition::Crossfade
            } else {
                Transition::HardCut
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Test code is allowed to unwrap/panic — idiomatic in tests, and the crate's
    // `-D warnings` clippy gate would otherwise fail on them.
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    /// The three rates that matter: CD, the video/Bluetooth default, and hi-res.
    const RATES: [f32; 3] = [44_100.0, 48_000.0, 96_000.0];

    /// Index of the 1 kHz band, so tests can name it instead of writing `5`.
    const BAND_1K: usize = 5;

    /// RMS of a unit sine at `freq` after passing through `eq`, measured over the
    /// second half of one second of audio so the filter's start-up transient has
    /// settled. This is the measurement the EQ tests read.
    fn sine_rms(eq: &mut Eq, rate: f32, freq: f32) -> f32 {
        let samples = rate as usize;
        let settle = samples / 2;
        let mut sum = 0.0f64;
        let mut count = 0usize;
        let mut frame = [0.0f32; 1];
        for i in 0..samples {
            frame[0] = (2.0 * PI * freq * i as f32 / rate).sin();
            eq.process_frame(&mut frame);
            if i >= settle {
                sum += f64::from(frame[0]) * f64::from(frame[0]);
                count += 1;
            }
        }
        (sum / count as f64).sqrt() as f32
    }

    // -----------------------------------------------------------------------
    // Biquad / EQ
    // -----------------------------------------------------------------------

    #[test]
    fn a_peaking_filter_boosts_its_centre_by_exactly_its_gain() {
        for rate in RATES {
            for freq in EQ_BANDS_HZ {
                let filter = Biquad::peaking(rate, freq, EQ_DEFAULT_Q, EQ_MAX_GAIN_DB);
                let measured = filter.magnitude_db_at(rate, freq);
                assert!(
                    (measured - EQ_MAX_GAIN_DB).abs() < 0.5,
                    "+{EQ_MAX_GAIN_DB} dB asked at {freq} Hz / {rate} Hz, measured {measured:.3} dB"
                );
            }
        }
    }

    #[test]
    fn a_peaking_filter_cuts_its_centre_by_exactly_its_gain() {
        for rate in RATES {
            for freq in EQ_BANDS_HZ {
                let filter = Biquad::peaking(rate, freq, EQ_DEFAULT_Q, -EQ_MAX_GAIN_DB);
                let measured = filter.magnitude_db_at(rate, freq);
                assert!(
                    (measured + EQ_MAX_GAIN_DB).abs() < 0.5,
                    "-{EQ_MAX_GAIN_DB} dB asked at {freq} Hz / {rate} Hz, measured {measured:.3} dB"
                );
            }
        }
    }

    #[test]
    fn a_peaking_filter_is_flat_far_from_its_centre() {
        // A peaking filter is not a shelf. If this fails, the band has gained a
        // low/high shelf and every other band's centre reading is a lie.
        let rate = 48_000.0;
        let filter = Biquad::peaking(rate, 1_000.0, EQ_DEFAULT_Q, EQ_MAX_GAIN_DB);
        for probe in [31.0, 62.0, 8_000.0, 16_000.0] {
            let measured = filter.magnitude_db_at(rate, probe);
            assert!(
                measured.abs() < 1.0,
                "a 1 kHz band moved {probe} Hz by {measured:.3} dB"
            );
        }
    }

    #[test]
    fn a_band_at_zero_db_is_bit_for_bit_transparent() {
        let mut eq = Eq::new(48_000.0, 2);
        let mut frame = [0.0f32; 2];
        for i in 0..512 {
            frame[0] = (i as f32 * 0.1).sin() * 0.5;
            frame[1] = (i as f32 * 0.07).cos() * 0.25;
            let expected = frame;
            eq.process_frame(&mut frame);
            assert!(
                frame == expected,
                "a flat EQ changed sample {i}: {frame:?} != {expected:?}"
            );
        }
    }

    #[test]
    fn a_boosted_band_raises_the_energy_at_its_frequency() {
        // Measured end to end: one second of a 1 kHz sine through a flat EQ, then
        // through the same EQ with the 1 kHz band at +12 dB, compared in dB.
        let rate = 48_000.0;
        let mut flat = Eq::new(rate, 1);
        let mut boosted = Eq::new(rate, 1);
        boosted.set_gain_db(BAND_1K, EQ_MAX_GAIN_DB);

        let reference = sine_rms(&mut flat, rate, 1_000.0);
        let measured = sine_rms(&mut boosted, rate, 1_000.0);
        let gain_db = 20.0 * (measured / reference).log10();

        assert!(
            (gain_db - EQ_MAX_GAIN_DB).abs() < 0.5,
            "1 kHz at +{EQ_MAX_GAIN_DB} dB changed 1 kHz energy by {gain_db:.2} dB"
        );
    }

    #[test]
    fn a_whole_block_is_filtered_exactly_as_frame_by_frame() {
        // The block API exists because a device hands over a buffer, not a frame. If
        // it ever advanced a channel's filter state differently from the frame API,
        // the same audio would sound different depending on the buffer size it
        // arrived in — which is the kind of defect a listening test forgives.
        let rate = 48_000.0;
        let frames = rate as usize;
        let mut input = vec![0.0f32; frames * 2];
        for frame in 0..frames {
            let value = (2.0 * PI * 1_000.0 * frame as f32 / rate).sin();
            input[frame * 2] = value;
            input[frame * 2 + 1] = value;
        }

        let mut by_block = Eq::new(rate, 2);
        by_block.set_gain_db(BAND_1K, EQ_MAX_GAIN_DB);
        let mut block = input.clone();
        by_block.process_interleaved(&mut block);

        let mut by_frame = Eq::new(rate, 2);
        by_frame.set_gain_db(BAND_1K, EQ_MAX_GAIN_DB);
        let mut frames = input.clone();
        for frame in frames.chunks_mut(2) {
            by_frame.process_frame(frame);
        }

        assert_eq!(block, frames, "block and frame paths diverged");

        // And it really filtered: a +12 dB 1 kHz band on a 1 kHz sine is +12 dB of
        // energy, measured after the filter's start-up transient has settled.
        let settle = frames.len() / 2;
        let rms = |samples: &[f32]| {
            let sum: f64 = samples[settle..]
                .iter()
                .map(|s| f64::from(*s) * f64::from(*s))
                .sum();
            (sum / (samples.len() - settle) as f64).sqrt() as f32
        };
        let gain_db = 20.0 * (rms(&block) / rms(&input)).log10();
        assert!(
            (gain_db - EQ_MAX_GAIN_DB).abs() < 0.5,
            "a +12 dB band moved a 1 kHz sine by {gain_db:.2} dB"
        );
    }

    #[test]
    fn a_partial_trailing_frame_is_left_untouched() {
        // A buffer whose length is not a whole number of frames is not something a
        // device hands over, but a half-filtered frame would advance two channels'
        // state with one channel's input, and that would outlive the buffer.
        let mut eq = Eq::new(48_000.0, 2);
        eq.set_gain_db(BAND_1K, EQ_MAX_GAIN_DB);
        let mut block = vec![0.5f32; 5];
        let before = block.clone();
        eq.process_interleaved(&mut block);

        assert_eq!(block[4], before[4], "the odd sample belongs to no frame");
        assert_ne!(
            block[..4],
            before[..4],
            "the two whole frames were not filtered"
        );
    }

    #[test]
    fn adjacent_bands_cascade_and_sum() {
        // Ten sliders behave like a graphic EQ only because neighbouring bands
        // overlap. If this stops being true, the UI is lying about its shape.
        let rate = 48_000.0;
        let mut single = Eq::new(rate, 1);
        single.set_gain_db(BAND_1K, 6.0);

        let mut pair = Eq::new(rate, 1);
        pair.set_gain_db(BAND_1K, 6.0);
        pair.set_gain_db(BAND_1K + 1, 6.0); // 2 kHz, one octave up

        let one_band = sine_rms(&mut single, rate, 1_000.0);
        let two_bands = sine_rms(&mut pair, rate, 1_000.0);
        assert!(
            two_bands > one_band,
            "boosting 2 kHz must lift 1 kHz too: {two_bands} !> {one_band}"
        );
    }

    #[test]
    fn every_band_is_stable_at_every_supported_rate() {
        // An unstable biquad produces NaN/inf within a few hundred samples of an
        // impulse. A magnitude-at-centre check would still pass with a sign error
        // in the poles, so this drives the filter and watches the output.
        for rate in RATES {
            for freq in EQ_BANDS_HZ {
                for gain_db in [EQ_MAX_GAIN_DB, -EQ_MAX_GAIN_DB] {
                    let mut filter = Biquad::peaking(rate, freq, EQ_DEFAULT_Q, gain_db);
                    let mut peak = 0.0f32;
                    for i in 0..4_800 {
                        let y = filter.process(if i == 0 { 1.0 } else { 0.0 });
                        assert!(
                            y.is_finite(),
                            "{freq} Hz @ {gain_db} dB / {rate} Hz produced {y} at sample {i}"
                        );
                        peak = peak.max(y.abs());
                    }
                    assert!(
                        peak < 100.0,
                        "{freq} Hz @ {gain_db} dB / {rate} Hz rang up to {peak}"
                    );
                }
            }
        }
    }

    #[test]
    fn channels_do_not_bleed_into_each_other() {
        let rate = 48_000.0;
        let mut eq = Eq::new(rate, 2);
        eq.set_gain_db(BAND_1K, EQ_MAX_GAIN_DB);
        let mut frame = [0.0f32; 2];
        let mut right_peak = 0.0f32;
        for i in 0..4_800 {
            frame[0] = (2.0 * PI * 1_000.0 * i as f32 / rate).sin();
            frame[1] = 0.0;
            eq.process_frame(&mut frame);
            right_peak = right_peak.max(frame[1].abs());
        }
        assert!(
            right_peak == 0.0,
            "a boost on the left channel disturbed the silent right channel by {right_peak}"
        );
    }

    #[test]
    fn band_gain_is_clamped_to_the_documented_range() {
        let mut eq = Eq::new(48_000.0, 2);
        eq.set_gain_db(0, 99.0);
        assert_eq!(eq.gain_db(0), EQ_MAX_GAIN_DB);
        eq.set_gain_db(0, -99.0);
        assert_eq!(eq.gain_db(0), -EQ_MAX_GAIN_DB);
        eq.set_gain_db(0, f32::NAN);
        assert_eq!(eq.gain_db(0), 0.0);
    }

    #[test]
    fn an_out_of_range_band_index_is_ignored_not_a_panic() {
        let mut eq = Eq::new(48_000.0, 2);
        eq.set_gain_db(99, EQ_MAX_GAIN_DB);
        eq.set_gain_db(usize::MAX, EQ_MAX_GAIN_DB);
        assert!(eq.is_flat());
        assert_eq!(eq.gain_db(99), 0.0);
    }

    #[test]
    fn a_preset_sets_every_band_and_flat_is_flat() {
        let mut eq = Eq::new(48_000.0, 2);
        eq.set_all_gains_db(&[3.0; 10]);
        assert!(!eq.is_flat());
        assert_eq!(eq.gains_db(), [3.0; 10]);

        eq.set_all_gains_db(&[0.0, 0.0]);
        assert_eq!(
            eq.gains_db()[5],
            3.0,
            "a short slice must not clear other bands"
        );

        eq.set_all_gains_db(&[0.0; 10]);
        assert!(eq.is_flat());
    }

    // -----------------------------------------------------------------------
    // ReplayGain
    // -----------------------------------------------------------------------

    #[test]
    fn gain_to_linear_matches_the_decibel_definition() {
        assert!((gain_to_linear(0.0) - 1.0).abs() < 1e-6);
        assert!((gain_to_linear(6.0) - 1.9953).abs() < 1e-3);
        assert!((gain_to_linear(-6.0) - 0.5012).abs() < 1e-3);
        assert!((gain_to_linear(20.0) - 10.0).abs() < 1e-4);
    }

    // --- The tag selection rule --------------------------------------------
    //
    // Ported case for case from `src/lib/services/__tests__/replaygain.test.ts`,
    // which was the specification while the rule lived in the webview. The
    // rule is here now, so the rule's tests are here too.

    fn tags(
        track_gain: Option<f64>,
        album_gain: Option<f64>,
        track_peak: Option<f64>,
        album_peak: Option<f64>,
    ) -> ReplayGainTags {
        ReplayGainTags {
            track_gain,
            album_gain,
            track_peak,
            album_peak,
        }
    }

    #[test]
    fn the_mode_off_selects_nothing() {
        assert!(select_gain(ReplayGainMode::Off, &tags(Some(-6.0), None, None, None)).is_none());
    }

    #[test]
    fn a_missing_gain_selects_nothing() {
        assert!(select_gain(ReplayGainMode::Track, &ReplayGainTags::NONE).is_none());
        assert!(
            select_gain(ReplayGainMode::Track, &tags(None, None, None, None)).is_none(),
            "a null gain is no gain"
        );
    }

    #[test]
    fn track_mode_takes_the_track_tag() {
        let selected = select_gain(
            ReplayGainMode::Track,
            &tags(Some(-6.0206), Some(-1.0), Some(0.8), None),
        )
        .expect("a gain is selected");
        assert!((selected.gain_db - -6.0206).abs() < 1e-4);
        assert_eq!(selected.peak, Some(0.8));
    }

    #[test]
    fn album_mode_takes_the_album_tag_and_falls_back_to_the_track_one() {
        let selected = select_gain(
            ReplayGainMode::Album,
            &tags(Some(-12.0), Some(-6.0206), Some(0.9), Some(0.7)),
        )
        .expect("a gain is selected");
        assert!((selected.gain_db - -6.0206).abs() < 1e-4);
        assert_eq!(selected.peak, Some(0.7));

        // Album mode with no album tags: the track pair, not unity.
        let selected = select_gain(
            ReplayGainMode::Album,
            &tags(Some(-6.0206), None, Some(0.7), None),
        )
        .expect("a gain is selected");
        assert!((selected.gain_db - -6.0206).abs() < 1e-4);
        assert_eq!(selected.peak, Some(0.7));
    }

    #[test]
    fn a_zero_negative_or_non_finite_peak_is_no_peak_at_all() {
        // A peak of 0 would otherwise be read as "anything clips", i.e. gain 0.
        for peak in [Some(0.0), Some(-0.5), Some(f64::NAN), Some(f64::INFINITY)] {
            let selected = select_gain(ReplayGainMode::Track, &tags(Some(3.0), None, peak, None))
                .expect("a gain is selected");
            assert_eq!(selected.peak, None, "peak {peak:?} is not a peak");
        }
    }

    #[test]
    fn a_non_finite_gain_is_no_gain_at_all() {
        for gain in [Some(f64::NAN), Some(f64::INFINITY)] {
            assert!(
                select_gain(ReplayGainMode::Track, &tags(gain, None, None, None)).is_none(),
                "gain {gain:?} is not a gain"
            );
        }
    }

    #[test]
    fn the_settings_carry_the_selection_with_clip_prevention_on() {
        let settings = ReplayGainSettings::for_tags(
            ReplayGainMode::Track,
            &tags(Some(-6.0206), Some(-1.0), Some(0.8), None),
        );
        assert!((settings.gain_db - -6.0206).abs() < 1e-4);
        assert_eq!(settings.preamp_db, 0.0);
        assert_eq!(settings.peak, Some(0.8));
        assert!(settings.prevent_clip, "clip prevention is on");
    }

    #[test]
    fn the_settings_are_the_identity_without_tags() {
        let settings = ReplayGainSettings::for_tags(ReplayGainMode::Track, &ReplayGainTags::NONE);
        assert_eq!(settings, ReplayGainSettings::NONE);
        assert!((settings.linear_gain() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn the_mode_off_gives_the_identity_even_with_tags() {
        let settings = ReplayGainSettings::for_tags(
            ReplayGainMode::Off,
            &tags(Some(-6.0206), None, Some(0.8), None),
        );
        assert_eq!(settings, ReplayGainSettings::NONE);
    }

    /// The anti-drift assertion, in its Rust form: the settings the engine
    /// applies and the multiplier they resolve to are the same number
    /// expressed twice.
    #[test]
    fn the_settings_and_the_multiplier_agree() {
        let cases = [
            (
                ReplayGainMode::Track,
                tags(Some(-6.0206), Some(-1.0), Some(0.9), None),
            ),
            (
                ReplayGainMode::Album,
                tags(Some(-3.0), Some(-6.0206), None, Some(0.95)),
            ),
            (ReplayGainMode::Album, tags(Some(-8.5), None, None, None)),
        ];
        for (mode, tags) in cases {
            let settings = ReplayGainSettings::for_tags(mode, &tags);
            let expected = 10f32.powf(settings.gain_db / 20.0);
            assert!(
                (settings.linear_gain() - expected).abs() < 1e-4,
                "{mode:?}: {} against {expected}",
                settings.linear_gain()
            );
        }
    }

    #[test]
    fn no_tags_and_no_preamp_is_exactly_unity() {
        assert!((ReplayGainSettings::NONE.linear_gain() - 1.0).abs() < 1e-9);
        assert!(ReplayGainSettings::NONE.resolved_db().abs() < 1e-4);
    }

    #[test]
    fn preamp_adds_to_the_tag_gain() {
        let with_preamp = ReplayGainSettings {
            gain_db: -6.0,
            preamp_db: 3.0,
            ..ReplayGainSettings::NONE
        };
        let without = ReplayGainSettings {
            gain_db: -6.0,
            ..ReplayGainSettings::NONE
        };
        let expected = gain_to_linear(-3.0);
        assert!((with_preamp.linear_gain() - expected).abs() < 1e-6);
        assert!(with_preamp.linear_gain() > without.linear_gain());
    }

    #[test]
    fn clip_prevention_never_lets_peak_times_gain_exceed_unity() {
        let settings = ReplayGainSettings {
            gain_db: 12.0,
            peak: Some(0.9),
            prevent_clip: true,
            ..ReplayGainSettings::NONE
        };
        let applied = 0.9 * settings.linear_gain();
        assert!(
            (applied - 1.0).abs() < 1e-6,
            "peak 0.9 at +12 dB must be scaled to reach exactly 1.0, got {applied}"
        );
    }

    #[test]
    fn clip_prevention_leaves_a_gain_that_already_fits_alone() {
        let settings = ReplayGainSettings {
            peak: Some(0.5),
            prevent_clip: true,
            ..ReplayGainSettings::NONE
        };
        assert!((settings.linear_gain() - 1.0).abs() < 1e-9);
    }

    #[test]
    fn clip_prevention_off_keeps_the_requested_gain() {
        let settings = ReplayGainSettings {
            gain_db: 12.0,
            peak: Some(0.9),
            prevent_clip: false,
            ..ReplayGainSettings::NONE
        };
        assert!((settings.linear_gain() - gain_to_linear(12.0)).abs() < 1e-6);
    }

    #[test]
    fn clip_prevention_without_a_peak_or_with_a_zero_peak_is_safe() {
        let no_peak = ReplayGainSettings {
            gain_db: 12.0,
            prevent_clip: true,
            ..ReplayGainSettings::NONE
        };
        let zero_peak = ReplayGainSettings {
            gain_db: 12.0,
            peak: Some(0.0),
            prevent_clip: true,
            ..ReplayGainSettings::NONE
        };
        assert!((no_peak.linear_gain() - gain_to_linear(12.0)).abs() < 1e-6);
        assert!((zero_peak.linear_gain() - gain_to_linear(12.0)).abs() < 1e-6);
    }

    // -----------------------------------------------------------------------
    // Crossfade
    // -----------------------------------------------------------------------

    #[test]
    fn crossfade_is_equal_power_from_start_to_finish() {
        let fade = Crossfade::new(5.0, 48_000.0);
        for step in 0..=100u64 {
            let mut f = fade;
            f.position = (f.total_samples * step / 100).min(f.total_samples);
            let (outgoing, incoming) = f.gains();
            let power = outgoing * outgoing + incoming * incoming;
            assert!(
                (power - 1.0).abs() < 1e-5,
                "power {power} at step {step}/100"
            );
        }
    }

    #[test]
    fn crossfade_endpoints_are_fully_out_then_fully_in() {
        let fade = Crossfade::new(2.0, 48_000.0);

        let (outgoing, incoming) = fade.gains();
        assert!((outgoing - 1.0).abs() < 1e-6 && incoming.abs() < 1e-6);

        let mut done = fade;
        done.position = done.total_samples;
        let (outgoing, incoming) = done.gains();
        assert!(outgoing.abs() < 1e-6 && (incoming - 1.0).abs() < 1e-6);
    }

    #[test]
    fn crossfade_length_is_clamped_to_one_to_twelve_seconds() {
        assert_eq!(clamp_crossfade_seconds(0.5), MIN_CROSSFADE_SECONDS);
        assert_eq!(clamp_crossfade_seconds(30.0), MAX_CROSSFADE_SECONDS);
        assert_eq!(clamp_crossfade_seconds(5.0), 5.0);
    }

    #[test]
    fn a_zero_negative_or_nan_crossfade_request_means_off() {
        assert_eq!(clamp_crossfade_seconds(0.0), 0.0);
        assert_eq!(clamp_crossfade_seconds(-1.0), 0.0);
        assert_eq!(clamp_crossfade_seconds(f32::NAN), 0.0);
    }

    #[test]
    fn crossfade_is_sample_accurate_and_finishes() {
        let mut fade = Crossfade::new(1.0, 1_000.0);
        assert_eq!(fade.total_samples(), 1_000);
        assert_eq!(fade.position(), 0);
        assert!(!fade.is_done());

        for _ in 0..1_000 {
            fade.advance();
        }
        assert!(fade.is_done());

        // Past the end it saturates rather than wrapping.
        fade.advance();
        assert_eq!(fade.position(), 1_000);
    }

    // -----------------------------------------------------------------------
    // The gapless rule
    // -----------------------------------------------------------------------

    #[test]
    fn the_gapless_rule_decides_every_transition() {
        use Transition::{Crossfade, Gapless, HardCut};
        use TransitionReason::{AlbumContiguous, Boundary, Stream, UserSkip};

        let cases = [
            // (reason, gapless, crossfade seconds, expected)
            (AlbumContiguous, true, 5.0, Gapless),
            (AlbumContiguous, false, 5.0, HardCut),
            (AlbumContiguous, true, 0.0, Gapless),
            (Boundary, true, 5.0, Crossfade),
            (Boundary, false, 5.0, Crossfade),
            (Boundary, true, 0.0, HardCut),
            (UserSkip, true, 5.0, HardCut),
            (UserSkip, false, 12.0, HardCut),
            (Stream, true, 5.0, HardCut),
            (Stream, true, 0.0, HardCut),
        ];

        for (reason, gapless, crossfade_seconds, expected) in cases {
            let got = plan_transition(TransitionRequest {
                reason,
                gapless,
                crossfade_seconds,
            });
            assert_eq!(
                got, expected,
                "{reason:?} gapless={gapless} crossfade={crossfade_seconds}s should be {expected:?}"
            );
        }
    }

    #[test]
    fn a_nan_crossfade_length_is_not_treated_as_on() {
        let decision = plan_transition(TransitionRequest {
            reason: TransitionReason::Boundary,
            gapless: false,
            crossfade_seconds: f32::NAN,
        });
        assert_eq!(decision, Transition::HardCut);
    }
}
