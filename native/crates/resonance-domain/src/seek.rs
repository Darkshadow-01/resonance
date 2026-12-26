use serde::{Deserialize, Serialize};

/// Explicit seek model. The UI never guesses whether scrubbing works.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeekCapability {
    /// Local offline file: exact sample-level seek via decoder.
    ExactLocal,
    /// Remote original with `Accept-Ranges: bytes`.
    RangeHttp,
    /// Remote transcode where server supports `timeOffset` stream restart.
    TranscodeOffset,
    /// Sequential transcode without offset support; clamp to buffered frontier.
    BufferedOnly { max_seekable_ms: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeekAction {
    ExactSample { target_ms: u64 },
    RangeRestart { target_ms: u64 },
    TranscodeRestart { target_sec: u32 },
    ClampedBuffered { target_ms: u64 },
}

impl SeekCapability {
    pub fn plan(self, requested_ms: u64, duration_ms: u64) -> SeekAction {
        let clamped = requested_ms.min(duration_ms);
        match self {
            Self::ExactLocal => SeekAction::ExactSample { target_ms: clamped },
            Self::RangeHttp => SeekAction::RangeRestart { target_ms: clamped },
            Self::TranscodeOffset => SeekAction::TranscodeRestart {
                target_sec: (clamped / 1_000) as u32,
            },
            Self::BufferedOnly { max_seekable_ms } => SeekAction::ClampedBuffered {
                target_ms: clamped.min(max_seekable_ms),
            },
        }
    }
}
