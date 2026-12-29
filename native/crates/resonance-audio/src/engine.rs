use crate::decode::TrackDecoder;
use crate::dsp::DspChain;
use crate::metrics::AtomicAudioMetrics;
use crate::ring_buffer::SpscPcmRing;
use crate::source::ByteSource;
use resonance_domain::EqProfile;
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackPhase {
    Idle,
    Buffering,
    Playing,
    Paused,
    Stalled,
    Ended,
}

#[derive(Debug, Clone)]
pub struct AudioConfig {
    pub output_sample_rate_hz: u32,
    pub channels: u16,
    /// Mobile default: ~4 MB decoded PCM (~20 s stereo f32 @ 48 kHz).
    pub pcm_ring_samples: usize,
}

impl Default for AudioConfig {
    fn default() -> Self {
        Self {
            output_sample_rate_hz: 48_000,
            channels: 2,
            pcm_ring_samples: 48_000 * 2 * 10,
        }
    }
}

pub enum AudioCommand {
    LoadActive {
        source: Box<dyn ByteSource>,
        hint_ext: Option<String>,
        replay_gain_linear: f32,
        autoplay: bool,
        token: u64,
        track_id: String,
        start_position_ms: u64,
        queue_version: u64,
    },
    /// Dual-slot gapless preload triggered at 80% progress or 15 s remaining.
    PreloadNext {
        source: Box<dyn ByteSource>,
        hint_ext: Option<String>,
        replay_gain_linear: f32,
        token: u64,
        track_id: String,
        queue_version: u64,
    },
    InvalidatePreload {
        token: u64,
        queue_version: u64,
    },
    Unload {
        token: u64,
    },
    Play,
    Pause,
    SeekMs(u64),
    ApplyEq {
        profile: EqProfile,
    },
    SetReplayGain {
        linear_gain: f32,
    },
    Clear,
}

/// Core audio engine shared by iOS (`AVAudioSourceNode`), Android (`Oboe`), and desktop.
///
/// The OS audio thread calls `render_interleaved_f32` exclusively.
/// The decode thread pumps `active` / `next` decoders through `DspChain` into `ring`.
pub struct AudioEngine {
    config: AudioConfig,
    ring: SpscPcmRing,
    pub metrics: Arc<AtomicAudioMetrics>,
    // Tracked purely on the real-time render thread to fade smoothly on underrun.
    last_sample_l: f32,
    last_sample_r: f32,
    // Owned by decode thread in production worker loop.
    pub dsp: DspChain,
    active: Option<TrackDecoder>,
    next_slot: Option<TrackDecoder>,
    scratch: Vec<f32>,
}

impl AudioEngine {
    pub fn new(config: AudioConfig) -> Self {
        let metrics = Arc::new(AtomicAudioMetrics::new());
        metrics
            .sample_rate_hz
            .store(config.output_sample_rate_hz, Ordering::Relaxed);
        let dsp = DspChain::new(config.output_sample_rate_hz);
        Self {
            ring: SpscPcmRing::with_capacity(config.pcm_ring_samples),
            dsp,
            config,
            metrics,
            last_sample_l: 0.0,
            last_sample_r: 0.0,
            active: None,
            next_slot: None,
            scratch: Vec::with_capacity(8192),
        }
    }

    pub fn ring(&self) -> &SpscPcmRing {
        &self.ring
    }

    /// Real-time OS audio pull callback.
    ///
    /// GUARANTEES:
    /// - Zero heap allocations
    /// - Zero mutex locks
    /// - Zero syscalls
    /// - On underrun, ramps last sample cleanly to zero over up to 64 frames (never pops).
    #[inline]
    pub fn render_interleaved_f32(&mut self, out: &mut [f32]) -> usize {
        if !self.metrics.is_playing.load(Ordering::Acquire) {
            out.fill(0.0);
            return out.len();
        }

        let ch = self.config.channels.max(1) as usize;
        let read = self.ring.pop_slice(out);

        if read >= ch {
            self.last_sample_l = out[read - ch];
            self.last_sample_r = if ch > 1 {
                out[read - ch + 1]
            } else {
                self.last_sample_l
            };
            let frames = (read / ch) as u64;
            self.metrics
                .position_frames
                .fetch_add(frames, Ordering::Relaxed);
        }

        if read < out.len() {
            // Underrun: fade down cleanly over at most 64 frames so hardware never clicks.
            self.metrics.underrun_count.fetch_add(1, Ordering::Relaxed);
            let remaining_frames = (out.len() - read) / ch;
            let fade_frames = remaining_frames.min(64);
            for f in 0..remaining_frames {
                let gain = if f < fade_frames && fade_frames > 0 {
                    1.0 - ((f + 1) as f32 / fade_frames as f32)
                } else {
                    0.0
                };
                let base = read + f * ch;
                if base < out.len() {
                    out[base] = self.last_sample_l * gain;
                }
                if ch > 1 && base + 1 < out.len() {
                    out[base + 1] = self.last_sample_r * gain;
                }
                for extra in 2..ch {
                    if base + extra < out.len() {
                        out[base + extra] = 0.0;
                    }
                }
            }
            self.last_sample_l = 0.0;
            self.last_sample_r = 0.0;
        }

        out.len()
    }

    /// Decode-thread pump step. Promotes `next_slot` seamlessly on EOF for gapless playback.
    pub fn pump_decode(&mut self) {
        if self.ring.available_write() < 4096 {
            return;
        }
        let Some(decoder) = self.active.as_mut() else {
            return;
        };
        self.scratch.clear();
        match decoder.decode_next(&mut self.scratch) {
            Ok(true) => {
                if !self.scratch.is_empty() {
                    // TODO: Engage Rubato resampler here when decoder.info.sample_rate_hz != config.output_sample_rate_hz.
                    let (pl, pr) = self
                        .dsp
                        .process_interleaved(&mut self.scratch, self.config.channels as usize);
                    self.metrics.store_peaks(pl, pr);
                    self.ring.push_slice(&self.scratch);
                }
            }
            Ok(false) => {
                // Gapless transition: promote preloaded slot immediately inside the same pump.
                self.active = self.next_slot.take();
                if self.active.is_none() {
                    self.metrics.is_playing.store(false, Ordering::Release);
                }
            }
            Err(_) => {
                // TODO: Forward structured error over non-RT event ring to control plane.
                self.metrics.is_playing.store(false, Ordering::Release);
            }
        }
    }

    pub fn install_active(&mut self, decoder: TrackDecoder, autoplay: bool) {
        self.ring.reset();
        self.dsp.set_sample_rate(self.config.output_sample_rate_hz);
        if let Some(frames) = decoder.info.duration_frames {
            self.metrics
                .duration_frames
                .store(frames, Ordering::Relaxed);
        }
        self.metrics.position_frames.store(0, Ordering::Relaxed);
        self.active = Some(decoder);
        self.metrics.is_playing.store(autoplay, Ordering::Release);
    }

    pub fn install_next_gapless(&mut self, decoder: TrackDecoder) {
        self.next_slot = Some(decoder);
    }

    pub fn set_playing(&self, playing: bool) {
        self.metrics.is_playing.store(playing, Ordering::Release);
    }
}
