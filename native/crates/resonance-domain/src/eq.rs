use crate::entities::OutputRouteSignature;
use crate::replaygain::ReplayGainMode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqFilterKind {
    Peaking,
    LowShelf,
    HighShelf,
    LowPass,
    HighPass,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EqBand {
    pub enabled: bool,
    pub kind: EqFilterKind,
    pub freq_hz: f32,
    pub gain_db: f32,
    pub q: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EqMode {
    Simple,
    Parametric,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EqProfile {
    pub id: String,
    pub name: String,
    pub mode: EqMode,
    pub enabled: bool,
    pub auto_preamp: bool,
    pub preamp_db: f32,
    /// Up to 16 bands; simple mode exposes 5 graphic bands.
    pub bands: Vec<EqBand>,
    pub updated_hlc: u64,
}

impl EqProfile {
    pub fn flat() -> Self {
        Self {
            id: "flat".into(),
            name: "Flat".into(),
            mode: EqMode::Simple,
            enabled: false,
            auto_preamp: true,
            preamp_db: 0.0,
            bands: [60.0, 230.0, 910.0, 3_600.0, 14_000.0]
                .into_iter()
                .map(|freq_hz| EqBand {
                    enabled: true,
                    kind: EqFilterKind::Peaking,
                    freq_hz,
                    gain_db: 0.0,
                    q: 1.0,
                })
                .collect(),
            updated_hlc: 0,
        }
    }

    /// Computes conservative negative headroom so boosted bands never clip.
    pub fn effective_preamp_db(&self) -> f32 {
        if !self.enabled {
            return 0.0;
        }
        if !self.auto_preamp {
            return self.preamp_db;
        }
        let max_boost = self
            .bands
            .iter()
            .filter(|b| b.enabled && b.gain_db > 0.0)
            .map(|b| b.gain_db)
            .fold(0.0_f32, f32::max);
        (self.preamp_db - max_boost).clamp(-24.0, 12.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputRule {
    pub id: String,
    /// Matches `OutputRouteSignature::transport`, or "*" for any transport.
    pub transport_pattern: String,
    /// Matches `OutputRouteSignature::device_key`, or "*" for transport default.
    pub device_pattern: String,
    pub eq_profile_id: String,
    pub replay_gain_mode: Option<ReplayGainMode>,
    pub updated_hlc: u64,
}

/// Deterministic match priority: exact device > transport default > wildcard > None.
pub fn resolve_output_rule<'a>(
    route: &OutputRouteSignature,
    rules: &'a [OutputRule],
) -> Option<&'a OutputRule> {
    rules
        .iter()
        .filter(|r| {
            (r.transport_pattern == "*" || r.transport_pattern == route.transport)
                && (r.device_pattern == "*" || r.device_pattern == route.device_key)
        })
        .max_by_key(|r| {
            let t_score = u8::from(r.transport_pattern != "*");
            let d_score = u8::from(r.device_pattern != "*") * 2;
            (d_score + t_score, r.updated_hlc)
        })
}
