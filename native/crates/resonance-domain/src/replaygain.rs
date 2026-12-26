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

pub fn select_replay_gain(
    mode: ReplayGainMode,
    meta: &ReplayGainMetadata,
    preamp_db: f32,
    prevent_clipping: bool,
) -> ReplayGainDecision {
    let (raw_gain, peak) = match mode {
        ReplayGainMode::Off => (0.0, None),
        ReplayGainMode::Track => (meta.track_gain_db.unwrap_or(0.0), meta.track_peak),
        ReplayGainMode::Album => (
            meta.album_gain_db.or(meta.track_gain_db).unwrap_or(0.0),
            meta.album_peak.or(meta.track_peak),
        ),
    };

    let mut gain_db = raw_gain + preamp_db;
    let mut linear = db_to_linear(gain_db);
    let mut clipped_prevented = false;

    if prevent_clipping {
        if let Some(p) = peak {
            if p > 0.0 && linear * p > 1.0 {
                linear = 1.0 / p;
                gain_db = 20.0 * linear.log10();
                clipped_prevented = true;
            }
        }
    }

    ReplayGainDecision {
        applied_gain_db: gain_db,
        linear_gain: linear.clamp(0.0, 4.0),
        clipped_prevented,
    }
}

#[inline]
pub fn db_to_linear(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}
