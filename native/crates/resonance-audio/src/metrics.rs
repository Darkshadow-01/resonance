use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Lane 3: Fast, lock-free playhead and meter telemetry.
/// Native shells poll this via `CADisplayLink` / `Choreographer` ONLY while
/// the player sheet or lyrics screen is visible. When hidden, polling stops.
pub struct AtomicAudioMetrics {
    pub is_playing: AtomicBool,
    pub position_frames: AtomicU64,
    pub buffered_frames: AtomicU64,
    pub duration_frames: AtomicU64,
    pub sample_rate_hz: AtomicU32,
    pub peak_left_bits: AtomicU32,
    pub peak_right_bits: AtomicU32,
    pub underrun_count: AtomicU32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioMetersSnapshot {
    pub is_playing: bool,
    pub position_ms: u64,
    pub buffered_ms: u64,
    pub duration_ms: u64,
    pub peak_left: f32,
    pub peak_right: f32,
    pub underrun_count: u32,
}

impl Default for AtomicAudioMetrics {
    fn default() -> Self {
        Self::new()
    }
}

impl AtomicAudioMetrics {
    pub const fn new() -> Self {
        Self {
            is_playing: AtomicBool::new(false),
            position_frames: AtomicU64::new(0),
            buffered_frames: AtomicU64::new(0),
            duration_frames: AtomicU64::new(0),
            sample_rate_hz: AtomicU32::new(48_000),
            peak_left_bits: AtomicU32::new(0),
            peak_right_bits: AtomicU32::new(0),
            underrun_count: AtomicU32::new(0),
        }
    }

    #[inline]
    pub fn store_peaks(&self, left: f32, right: f32) {
        self.peak_left_bits.store(left.to_bits(), Ordering::Relaxed);
        self.peak_right_bits
            .store(right.to_bits(), Ordering::Relaxed);
    }

    #[inline]
    pub fn snapshot(&self) -> AudioMetersSnapshot {
        let sr = self.sample_rate_hz.load(Ordering::Relaxed).max(1) as u64;
        let frames_to_ms = |f: u64| (f.saturating_mul(1_000)) / sr;
        AudioMetersSnapshot {
            is_playing: self.is_playing.load(Ordering::Acquire),
            position_ms: frames_to_ms(self.position_frames.load(Ordering::Relaxed)),
            buffered_ms: frames_to_ms(self.buffered_frames.load(Ordering::Relaxed)),
            duration_ms: frames_to_ms(self.duration_frames.load(Ordering::Relaxed)),
            peak_left: f32::from_bits(self.peak_left_bits.load(Ordering::Relaxed)),
            peak_right: f32::from_bits(self.peak_right_bits.load(Ordering::Relaxed)),
            underrun_count: self.underrun_count.load(Ordering::Relaxed),
        }
    }
}
