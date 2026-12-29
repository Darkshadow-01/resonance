use crate::hlc::HlcTimestamp;
use resonance_domain::{AppResult, EqProfile, OutputRule, QueueState};
use serde::{Deserialize, Serialize};

/// Heartbeat emitted ONLY by the currently playing device every ~8 seconds,
/// plus immediately on pause, seek, background, or track change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceHeartbeat {
    pub device_id: String,
    pub device_name: String,
    pub is_playing: bool,
    pub current_track_id: Option<String>,
    pub position_ms: u64,
    pub hlc: HlcTimestamp,
}

/// Wire payload for the optional self-hosted Continuity Relay.
/// Without a relay configured, Resonance degrades cleanly to OpenSubsonic `playQueue`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContinuitySnapshot {
    pub queue: QueueState,
    pub queue_hlc: HlcTimestamp,
    pub active_device: Option<DeviceHeartbeat>,
    pub eq_profiles: Vec<EqProfile>,
    pub output_rules: Vec<OutputRule>,
}

impl ContinuitySnapshot {
    /// Deterministic HLC merge: higher causal timestamp wins per slice.
    pub fn merge_remote(&mut self, remote: ContinuitySnapshot) -> bool {
        let mut changed = false;
        if remote.queue_hlc > self.queue_hlc {
            self.queue = remote.queue;
            self.queue_hlc = remote.queue_hlc;
            changed = true;
        }
        if let Some(remote_dev) = remote.active_device {
            let take = match &self.active_device {
                Some(local_dev) => remote_dev.hlc > local_dev.hlc,
                None => true,
            };
            if take {
                self.active_device = Some(remote_dev);
                changed = true;
            }
        }
        for rp in remote.eq_profiles {
            match self.eq_profiles.iter_mut().find(|p| p.id == rp.id) {
                Some(lp) if rp.updated_hlc > lp.updated_hlc => {
                    *lp = rp;
                    changed = true;
                }
                None => {
                    self.eq_profiles.push(rp);
                    changed = true;
                }
                _ => {}
            }
        }
        for rr in remote.output_rules {
            match self.output_rules.iter_mut().find(|r| r.id == rr.id) {
                Some(lr) if rr.updated_hlc > lr.updated_hlc => {
                    *lr = rr;
                    changed = true;
                }
                None => {
                    self.output_rules.push(rr);
                    changed = true;
                }
                _ => {}
            }
        }
        changed
    }
}

pub struct RelayClient {
    pub endpoint_url: String,
    pub bearer_token: String,
}

impl RelayClient {
    pub fn new(endpoint_url: String, bearer_token: String) -> Self {
        Self {
            endpoint_url,
            bearer_token,
        }
    }

    pub async fn push_heartbeat(&self, _heartbeat: &DeviceHeartbeat) -> AppResult<()> {
        // TODO: POST /v1/continuity/heartbeat when relay is enabled; WebSocket in foreground.
        Ok(())
    }

    pub async fn pull_snapshot(
        &self,
        _if_none_match: Option<&str>,
    ) -> AppResult<Option<ContinuitySnapshot>> {
        // TODO: Conditional GET /v1/continuity/snapshot with ETag for zero-cost background polling.
        Ok(None)
    }
}
