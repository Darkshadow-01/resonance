use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Hybrid Logical Clock timestamp packed as `(physical_ms, logical)` for
/// causal ordering across devices with skewed wall clocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct HlcTimestamp {
    pub physical_ms: u64,
    pub logical: u16,
}

impl HlcTimestamp {
    pub fn pack(self) -> u64 {
        (self.physical_ms << 16) | (self.logical as u64)
    }

    pub fn unpack(raw: u64) -> Self {
        Self {
            physical_ms: raw >> 16,
            logical: (raw & 0xFFFF) as u16,
        }
    }
}

impl Ord for HlcTimestamp {
    fn cmp(&self, other: &Self) -> Ordering {
        self.physical_ms
            .cmp(&other.physical_ms)
            .then_with(|| self.logical.cmp(&other.logical))
    }
}

impl PartialOrd for HlcTimestamp {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Default)]
pub struct HlcClock {
    last: Option<HlcTimestamp>,
}

impl HlcClock {
    pub fn tick(&mut self, wall_ms: u64) -> HlcTimestamp {
        let next = match self.last {
            Some(prev) if prev.physical_ms >= wall_ms => HlcTimestamp {
                physical_ms: prev.physical_ms,
                logical: prev.logical.saturating_add(1),
            },
            _ => HlcTimestamp {
                physical_ms: wall_ms,
                logical: 0,
            },
        };
        self.last = Some(next);
        next
    }

    pub fn merge(&mut self, remote: HlcTimestamp, wall_ms: u64) -> HlcTimestamp {
        let local = self.last.unwrap_or(HlcTimestamp {
            physical_ms: 0,
            logical: 0,
        });
        let max_phys = local.physical_ms.max(remote.physical_ms).max(wall_ms);
        let logical = if max_phys == local.physical_ms && max_phys == remote.physical_ms {
            local.logical.max(remote.logical).saturating_add(1)
        } else if max_phys == local.physical_ms {
            local.logical.saturating_add(1)
        } else if max_phys == remote.physical_ms {
            remote.logical.saturating_add(1)
        } else {
            0
        };
        let merged = HlcTimestamp {
            physical_ms: max_phys,
            logical,
        };
        self.last = Some(merged);
        merged
    }
}
