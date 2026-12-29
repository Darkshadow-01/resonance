use crate::entities::ReplayGainMetadata;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ReplayGainMode {
    Off,
    Track,
    #[default]
    Album,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReplayGainDecision {
    pub applied_gain_db: f32,
    pub linear_gain: f32,
    pub clipped_prevented: bool,
}

fn finite(value: Option<f32>) -> Option<f32> {
    value.filter(|v| v.is_finite())
}

fn valid_peak(value: Option<f32>) -> Option<f32> {
    value.filter(|v| v.is_finite() && *v > 0.0)
}

pub fn select_replay_gain(
    mode: ReplayGainMode,
    meta: &ReplayGainMetadata,
    preamp_db: f32,
    prevent_clipping: bool,
) -> ReplayGainDecision {
    if mode == ReplayGainMode::Off {
        return ReplayGainDecision {
            applied_gain_db: 0.0,
            linear_gain: 1.0,
            clipped_prevented: false,
        };
    }

    let (raw_gain, peak) = match mode {
        ReplayGainMode::Track => (
            finite(meta.track_gain_db).unwrap_or(0.0),
            valid_peak(meta.track_peak),
        ),
        ReplayGainMode::Album => (
            finite(meta.album_gain_db)
                .or_else(|| finite(meta.track_gain_db))
                .unwrap_or(0.0),
            valid_peak(meta.album_peak).or_else(|| valid_peak(meta.track_peak)),
        ),
        ReplayGainMode::Off => unreachable!("handled above"),
    };

    let gain_db = raw_gain
        + if preamp_db.is_finite() {
            preamp_db
        } else {
            0.0
        };
    let mut linear = db_to_linear(gain_db);
    let mut clipped_prevented = false;

    if prevent_clipping {
        if let Some(p) = peak {
            if linear * p > 1.0 {
                linear = 1.0 / p;
                clipped_prevented = true;
            }
        }
    }

    // Keep the gain inside the supported -120..+12 dB (0..4x) range and always
    // finite, even when server tags contain extreme or invalid values.
    linear = if linear.is_finite() {
        linear.clamp(1.0e-6, 4.0)
    } else if linear.is_sign_positive() {
        4.0
    } else {
        1.0e-6
    };
    ReplayGainDecision {
        applied_gain_db: 20.0 * linear.log10(),
        linear_gain: linear,
        clipped_prevented,
    }
}

#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}
