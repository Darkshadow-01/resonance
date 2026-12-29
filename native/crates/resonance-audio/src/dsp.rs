use resonance_domain::{db_to_linear, EqBand, EqFilterKind, EqProfile};
use std::f64::consts::PI;

const MAX_EQ_BANDS: usize = 16;
const MAX_CHANNELS: usize = 2;

#[derive(Debug, Clone)]
pub struct SignalPathReport {
    pub source_sample_rate_hz: u32,
    pub output_sample_rate_hz: u32,
    pub resampling_active: bool,
    pub eq_profile_id: String,
    pub eq_active: bool,
    pub replay_gain_db: f32,
    pub limiter_engaged: bool,
}

/// Direct Form II Transposed biquad in `f64` for low-frequency precision with zero limit cycles.
/// Coefficient changes are exponentially ramped per sample to avoid clicks on EQ edits.
#[derive(Debug, Clone, Copy)]
pub struct BiquadFilter {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    target_b0: f64,
    target_b1: f64,
    target_b2: f64,
    target_a1: f64,
    target_a2: f64,
    coeff_smoothing: f64,
    z1: [f64; MAX_CHANNELS],
    z2: [f64; MAX_CHANNELS],
}

impl BiquadFilter {
    pub const fn bypass() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            target_b0: 1.0,
            target_b1: 0.0,
            target_b2: 0.0,
            target_a1: 0.0,
            target_a2: 0.0,
            coeff_smoothing: 0.0,
            z1: [0.0; MAX_CHANNELS],
            z2: [0.0; MAX_CHANNELS],
        }
    }

    /// Robert Bristow-Johnson Audio EQ Cookbook coefficients.
    pub fn from_band(band: EqBand, sample_rate_hz: u32) -> Self {
        if !band.enabled || sample_rate_hz == 0 {
            return Self::bypass();
        }
        let fs = sample_rate_hz as f64;
        let f0 = (band.freq_hz as f64).clamp(10.0, fs * 0.49);
        let q = (band.q as f64).clamp(0.1, 20.0);
        let a = 10.0_f64.powf(band.gain_db as f64 / 40.0);
        let omega = 2.0 * PI * f0 / fs;
        let cos_w = omega.cos();
        let sin_w = omega.sin();
        let alpha = sin_w / (2.0 * q);

        let (b0, b1, b2, a0, a1, a2) = match band.kind {
            EqFilterKind::Peaking => (
                1.0 + alpha * a,
                -2.0 * cos_w,
                1.0 - alpha * a,
                1.0 + alpha / a,
                -2.0 * cos_w,
                1.0 - alpha / a,
            ),
            EqFilterKind::LowShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) - (a - 1.0) * cos_w + s),
                    2.0 * a * ((a - 1.0) - (a + 1.0) * cos_w),
                    a * ((a + 1.0) - (a - 1.0) * cos_w - s),
                    (a + 1.0) + (a - 1.0) * cos_w + s,
                    -2.0 * ((a - 1.0) + (a + 1.0) * cos_w),
                    (a + 1.0) + (a - 1.0) * cos_w - s,
                )
            }
            EqFilterKind::HighShelf => {
                let s = 2.0 * a.sqrt() * alpha;
                (
                    a * ((a + 1.0) + (a - 1.0) * cos_w + s),
                    -2.0 * a * ((a - 1.0) + (a + 1.0) * cos_w),
                    a * ((a + 1.0) + (a - 1.0) * cos_w - s),
                    (a + 1.0) - (a - 1.0) * cos_w + s,
                    2.0 * ((a - 1.0) - (a + 1.0) * cos_w),
                    (a + 1.0) - (a - 1.0) * cos_w - s,
                )
            }
            EqFilterKind::LowPass => (
                (1.0 - cos_w) * 0.5,
                1.0 - cos_w,
                (1.0 - cos_w) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w,
                1.0 - alpha,
            ),
            EqFilterKind::HighPass => (
                (1.0 + cos_w) * 0.5,
                -(1.0 + cos_w),
                (1.0 + cos_w) * 0.5,
                1.0 + alpha,
                -2.0 * cos_w,
                1.0 - alpha,
            ),
        };

        let inv_a0 = 1.0 / a0;
        let b0 = b0 * inv_a0;
        let b1 = b1 * inv_a0;
        let b2 = b2 * inv_a0;
        let a1 = a1 * inv_a0;
        let a2 = a2 * inv_a0;
        Self {
            b0,
            b1,
            b2,
            a1,
            a2,
            target_b0: b0,
            target_b1: b1,
            target_b2: b2,
            target_a1: a1,
            target_a2: a2,
            coeff_smoothing: 0.0,
            z1: [0.0; MAX_CHANNELS],
            z2: [0.0; MAX_CHANNELS],
        }
    }

    /// Advances coefficient smoothing once per frame so all channels share identical coefficients.
    #[inline]
    pub fn prepare_frame(&mut self) {
        let s = self.coeff_smoothing;
        if s > 0.0 {
            self.b0 += (self.target_b0 - self.b0) * s;
            self.b1 += (self.target_b1 - self.b1) * s;
            self.b2 += (self.target_b2 - self.b2) * s;
            self.a1 += (self.target_a1 - self.a1) * s;
            self.a2 += (self.target_a2 - self.a2) * s;
        }
    }

    #[inline]
    pub fn process(&mut self, channel: usize, x: f64) -> f64 {
        let ch = channel.min(MAX_CHANNELS - 1);
        let y = self.b0 * x + self.z1[ch];
        self.z1[ch] = self.b1 * x - self.a1 * y + self.z2[ch];
        self.z2[ch] = self.b2 * x - self.a2 * y;
        y
    }

    pub fn update_coeffs_preserving_state(&mut self, next: &BiquadFilter) {
        self.b0 = next.b0;
        self.b1 = next.b1;
        self.b2 = next.b2;
        self.a1 = next.a1;
        self.a2 = next.a2;
        self.set_target_coeffs(next);
    }

    /// Retargets coefficients while the current set ramps toward them per sample.
    pub fn retarget_preserving_state(&mut self, next: &BiquadFilter) {
        self.set_target_coeffs(next);
    }

    fn set_target_coeffs(&mut self, next: &BiquadFilter) {
        self.target_b0 = next.b0;
        self.target_b1 = next.b1;
        self.target_b2 = next.b2;
        self.target_a1 = next.a1;
        self.target_a2 = next.a2;
    }

    pub fn set_coeff_smoothing(&mut self, coeff: f64) {
        self.coeff_smoothing = coeff.clamp(0.0, 1.0);
    }

    pub fn reset(&mut self) {
        self.z1 = [0.0; MAX_CHANNELS];
        self.z2 = [0.0; MAX_CHANNELS];
    }
}

/// Complete decode-thread DSP chain: preamp + ReplayGain (20 ms ramp) + 16-band f64 EQ + soft limiter.
pub const LIMITER_CEILING: f64 = 0.966_050_878;

pub struct DspChain {
    sample_rate_hz: u32,
    filters: [BiquadFilter; MAX_EQ_BANDS],
    active_band_count: usize,
    current_gain: f64,
    target_gain: f64,
    gain_ramp_coeff: f64,
    limiter_ceiling: f64,
    limiter_engaged_last_block: bool,
}

impl DspChain {
    pub fn new(sample_rate_hz: u32) -> Self {
        let mut filters = [BiquadFilter::bypass(); MAX_EQ_BANDS];
        let coeff_smoothing = smoothing_coeff(sample_rate_hz, 20.0);
        for filter in &mut filters {
            filter.set_coeff_smoothing(coeff_smoothing);
        }
        Self {
            sample_rate_hz,
            filters,
            active_band_count: 0,
            current_gain: 1.0,
            target_gain: 1.0,
            gain_ramp_coeff: coeff_smoothing,
            // -0.3 dBTP soft ceiling prevents inter-sample clipping after EQ boosts.
            limiter_ceiling: LIMITER_CEILING,
            limiter_engaged_last_block: false,
        }
    }

    pub fn set_sample_rate(&mut self, sample_rate_hz: u32) {
        if self.sample_rate_hz == sample_rate_hz {
            return;
        }
        self.sample_rate_hz = sample_rate_hz;
        self.gain_ramp_coeff = smoothing_coeff(sample_rate_hz, 20.0);
        for filter in &mut self.filters {
            *filter = BiquadFilter::bypass();
            filter.set_coeff_smoothing(self.gain_ramp_coeff);
        }
    }

    pub fn apply_profile(&mut self, profile: &EqProfile, replay_gain_linear: f32) {
        let preamp = db_to_linear(profile.effective_preamp_db());
        self.target_gain = (preamp * replay_gain_linear) as f64;
        let count = profile.bands.len().min(MAX_EQ_BANDS);
        if count > self.active_band_count {
            self.active_band_count = count;
        }
        for i in 0..self.active_band_count {
            let next = if profile.enabled && i < count {
                BiquadFilter::from_band(profile.bands[i], self.sample_rate_hz)
            } else {
                BiquadFilter::bypass()
            };
            self.filters[i].retarget_preserving_state(&next);
        }
    }

    /// Processes interleaved PCM in place on the decode thread. Zero allocations.
    #[inline]
    pub fn process_interleaved(&mut self, samples: &mut [f32], channels: usize) -> (f32, f32) {
        let ch = channels.max(1);
        let mut peak_l = 0.0_f32;
        let mut peak_r = 0.0_f32;
        let mut limited = false;

        for frame in samples.chunks_mut(ch) {
            // 20 ms exponential gain ramp eliminates clicks on EQ/ReplayGain changes.
            self.current_gain += (self.target_gain - self.current_gain) * self.gain_ramp_coeff;
            let gain = self.current_gain;
            for filter in &mut self.filters[..self.active_band_count] {
                filter.prepare_frame();
            }

            for (c, sample) in frame.iter_mut().enumerate() {
                let mut v = (*sample as f64) * gain;
                for filter in &mut self.filters[..self.active_band_count] {
                    v = filter.process(c, v);
                }
                let abs_v = v.abs();
                if abs_v > self.limiter_ceiling {
                    limited = true;
                    // Smooth tanh knee that never exceeds the configured ceiling.
                    let excess = abs_v - self.limiter_ceiling;
                    let headroom = 1.0 - self.limiter_ceiling;
                    let compressed =
                        self.limiter_ceiling + headroom * (excess / headroom).tanh();
                    v = v.signum() * compressed.min(self.limiter_ceiling);
                }
                let out = v as f32;
                *sample = out;
                let a = out.abs();
                if c == 0 && a > peak_l {
                    peak_l = a;
                } else if c == 1 && a > peak_r {
                    peak_r = a;
                }
            }
        }

        self.limiter_engaged_last_block = limited;
        if ch == 1 {
            peak_r = peak_l;
        }
        (peak_l, peak_r)
    }

    pub fn limiter_engaged(&self) -> bool {
        self.limiter_engaged_last_block
    }
}

#[inline]
fn smoothing_coeff(sample_rate_hz: u32, tau_ms: f64) -> f64 {
    if sample_rate_hz == 0 {
        return 1.0;
    }
    1.0 - (-1.0 / (sample_rate_hz as f64 * (tau_ms / 1000.0))).exp()
}
