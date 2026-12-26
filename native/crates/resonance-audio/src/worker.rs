use crate::decode::TrackDecoder;
use crate::dsp::{DspChain, SignalPathReport};
use crate::engine::{AudioCommand, AudioConfig};
use crate::metrics::AtomicAudioMetrics;
use crate::resample::OptionalResampler;
use crate::ring_buffer::SpscPcmRing;
use resonance_domain::{AppError, EqProfile, ErrorCode};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// State shared strictly between the single decode thread (producer) and the
/// single OS audio callback thread (consumer).
///
/// The OS audio callback accesses ONLY `ring`, `metrics`, and its own `last_sample_*`
/// fields — zero heap allocation, zero mutexes, zero syscalls.
pub struct SharedRenderState {
    pub ring: SpscPcmRing,
    pub metrics: Arc<AtomicAudioMetrics>,
    channels: usize,
    last_sample_l: f32,
    last_sample_r: f32,
}

impl SharedRenderState {
    pub fn new(config: &AudioConfig) -> Self {
        let metrics = Arc::new(AtomicAudioMetrics::new());
        metrics
            .sample_rate_hz
            .store(config.output_sample_rate_hz, Ordering::Relaxed);
        Self {
            ring: SpscPcmRing::with_capacity(config.pcm_ring_samples),
            metrics,
            channels: config.channels.max(1) as usize,
            last_sample_l: 0.0,
            last_sample_r: 0.0,
        }
    }

    /// Real-time OS audio pull callback.
    /// Zero allocations. Zero locks. Zero syscalls.
    #[inline]
    pub fn render_interleaved_f32(&mut self, out: &mut [f32]) -> usize {
        if !self.metrics.is_playing.load(Ordering::Acquire) {
            out.fill(0.0);
            return out.len();
        }
        let ch = self.channels;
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
}

#[derive(Debug, Clone)]
pub enum AudioEvent {
    TrackStarted {
        signal_path: SignalPathReport,
        duration_ms: u64,
    },
    /// Emitted at 80% progress or <= 15s remaining so shell can trigger `PreloadNext`.
    NeedGaplessNext,
    Ended,
    Error(AppError),
}

/// Dedicated background decode & DSP thread owning `TrackDecoder`, `OptionalResampler`,
/// and `DspChain`. Communicates with the control plane over bounded/non-RT channels.
pub struct AudioWorker {
    cmd_tx: Sender<AudioCommand>,
    handle: Option<JoinHandle<()>>,
}

impl AudioWorker {
    pub fn spawn(
        config: AudioConfig,
        render: Arc<SharedRenderState>,
        event_tx: Sender<AudioEvent>,
    ) -> Result<Self, AppError> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("resonance-audio-decode".into())
            .spawn(move || run_decode_loop(config, render, cmd_rx, event_tx))
            .map_err(|e| AppError::new(ErrorCode::AudioOutput, format!("spawn decode thread: {e}"), false))?;

        Ok(Self {
            cmd_tx,
            handle: Some(handle),
        })
    }

    pub fn send(&self, cmd: AudioCommand) -> Result<(), AppError> {
        self.cmd_tx
            .send(cmd)
            .map_err(|_| AppError::new(ErrorCode::AudioOutput, "audio worker stopped", false))
    }
}

impl Drop for AudioWorker {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(AudioCommand::Clear);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn run_decode_loop(
    config: AudioConfig,
    render: Arc<SharedRenderState>,
    cmd_rx: Receiver<AudioCommand>,
    event_tx: Sender<AudioEvent>,
) {
    let mut dsp = DspChain::new(config.output_sample_rate_hz);
    let mut current_profile = EqProfile::flat();
    let mut active: Option<TrackDecoder> = None;
    let mut next_slot: Option<TrackDecoder> = None;
    let mut resampler =
        OptionalResampler::new(config.output_sample_rate_hz, config.output_sample_rate_hz, config.channels as usize)
            .ok();
    let mut decoded_pcm: Vec<f32> = Vec::with_capacity(8192);
    let mut resampled_pcm: Vec<f32> = Vec::with_capacity(16384);
    let mut requested_next = false;
    let mut awaiting_drain = false;

    loop {
        // Drain all pending control commands promptly without starving ring fill.
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::LoadActive {
                    source,
                    hint_ext,
                    replay_gain_linear,
                    autoplay,
                } => {
                    render.metrics.is_playing.store(false, Ordering::Release);
                    render.ring.reset();
                    awaiting_drain = false;
                    match TrackDecoder::open(source, hint_ext.as_deref()) {
                        Ok(dec) => {
                            let src_sr = dec.info.sample_rate_hz;
                            let dur_ms = dec
                                .info
                                .duration_frames
                                .map(|f| (f.saturating_mul(1_000)) / src_sr.max(1) as u64)
                                .unwrap_or(0);
                            render
                                .metrics
                                .duration_frames
                                .store(dec.info.duration_frames.unwrap_or(0), Ordering::Relaxed);
                            render.metrics.position_frames.store(0, Ordering::Relaxed);
                            resampler = OptionalResampler::new(
                                src_sr,
                                config.output_sample_rate_hz,
                                dec.info.channels.max(1) as usize,
                            )
                            .ok();
                            dsp.set_sample_rate(config.output_sample_rate_hz);
                            dsp.apply_profile(&current_profile, replay_gain_linear);
                            let report = SignalPathReport {
                                source_sample_rate_hz: src_sr,
                                output_sample_rate_hz: config.output_sample_rate_hz,
                                resampling_active: resampler.as_ref().is_some_and(OptionalResampler::is_active),
                                eq_profile_id: current_profile.id.clone(),
                                eq_active: current_profile.enabled,
                                replay_gain_db: if replay_gain_linear > 0.0 {
                                    20.0 * replay_gain_linear.log10()
                                } else {
                                    0.0
                                },
                                limiter_engaged: false,
                            };
                            active = Some(dec);
                            requested_next = false;
                            render.metrics.is_playing.store(autoplay, Ordering::Release);
                            let _ = event_tx.send(AudioEvent::TrackStarted {
                                signal_path: report,
                                duration_ms: dur_ms,
                            });
                        }
                        Err(e) => {
                            active = None;
                            let _ = event_tx.send(AudioEvent::Error(e));
                        }
                    }
                }
                AudioCommand::PreloadNext {
                    source,
                    hint_ext,
                    replay_gain_linear: _,
                } => {
                    if let Ok(dec) = TrackDecoder::open(source, hint_ext.as_deref()) {
                        next_slot = Some(dec);
                    }
                }
                AudioCommand::Play => {
                    render.metrics.is_playing.store(true, Ordering::Release);
                }
                AudioCommand::Pause => {
                    render.metrics.is_playing.store(false, Ordering::Release);
                }
                AudioCommand::SeekMs(target_ms) => {
                    if let Some(dec) = active.as_mut() {
                        let was_playing = render.metrics.is_playing.load(Ordering::Acquire);
                        render.metrics.is_playing.store(false, Ordering::Release);
                        render.ring.reset();
                        awaiting_drain = false;
                        if let Some(rs) = resampler.as_mut() {
                            rs.reset();
                        }
                        if let Err(e) = dec.seek_ms(target_ms) {
                            let _ = event_tx.send(AudioEvent::Error(e));
                        } else {
                            let frame = (target_ms.saturating_mul(config.output_sample_rate_hz as u64)) / 1_000;
                            render.metrics.position_frames.store(frame, Ordering::Relaxed);
                        }
                        render.metrics.is_playing.store(was_playing, Ordering::Release);
                    }
                }
                AudioCommand::ApplyEq {
                    profile,
                    replay_gain_linear,
                } => {
                    current_profile = profile;
                    dsp.apply_profile(&current_profile, replay_gain_linear);
                }
                AudioCommand::Clear => {
                    render.metrics.is_playing.store(false, Ordering::Release);
                    render.ring.reset();
                    return;
                }
            }
        }

        if awaiting_drain {
            if render.ring.available_read() == 0 {
                awaiting_drain = false;
                active = None;
                render.metrics.is_playing.store(false, Ordering::Release);
                let _ = event_tx.send(AudioEvent::Ended);
            } else {
                thread::sleep(Duration::from_millis(8));
            }
            continue;
        }

        // Sleep when paused/idle or ring is comfortably full — zero idle wakeups.
        if active.is_none()
            || !render.metrics.is_playing.load(Ordering::Acquire)
            || render.ring.available_write() < 8192
        {
            thread::sleep(Duration::from_millis(8));
            continue;
        }

        let Some(dec) = active.as_mut() else {
            continue;
        };

        // Trigger dual-slot preload at 80% progress or <= 15 s remaining.
        if !requested_next {
            if let Some(total) = dec.info.duration_frames {
                let pos = render.metrics.position_frames.load(Ordering::Relaxed);
                let remaining_frames = total.saturating_sub(pos);
                let threshold_15s = dec.info.sample_rate_hz as u64 * 15;
                if pos * 100 >= total * 80 || remaining_frames <= threshold_15s {
                    requested_next = true;
                    let _ = event_tx.send(AudioEvent::NeedGaplessNext);
                }
            }
        }

        decoded_pcm.clear();
        match dec.decode_next(&mut decoded_pcm) {
            Ok(true) => {
                if decoded_pcm.is_empty() {
                    continue;
                }
                resampled_pcm.clear();
                let res = match resampler.as_mut() {
                    Some(rs) => rs.process_interleaved(&decoded_pcm, &mut resampled_pcm),
                    None => {
                        resampled_pcm.extend_from_slice(&decoded_pcm);
                        Ok(())
                    }
                };
                if let Err(e) = res {
                    let _ = event_tx.send(AudioEvent::Error(e));
                    continue;
                }
                let (pl, pr) =
                    dsp.process_interleaved(&mut resampled_pcm, config.channels.max(1) as usize);
                render.metrics.store_peaks(pl, pr);
                render.ring.push_slice(&resampled_pcm);
                let buffered = (render.ring.available_read() / config.channels.max(1) as usize) as u64;
                render.metrics.buffered_frames.store(buffered, Ordering::Relaxed);
            }
            Ok(false) => {
                if let Some(next_dec) = next_slot.take() {
                    let src_sr = next_dec.info.sample_rate_hz;
                    resampler = OptionalResampler::new(
                        src_sr,
                        config.output_sample_rate_hz,
                        next_dec.info.channels.max(1) as usize,
                    )
                    .ok();
                    render
                        .metrics
                        .duration_frames
                        .store(next_dec.info.duration_frames.unwrap_or(0), Ordering::Relaxed);
                    render.metrics.position_frames.store(0, Ordering::Relaxed);
                    active = Some(next_dec);
                    requested_next = false;
                } else {
                    // Keep playing state until the audio callback drains buffered PCM.
                    awaiting_drain = true;
                }
            }
            Err(e) => {
                active = None;
                render.metrics.is_playing.store(false, Ordering::Release);
                let _ = event_tx.send(AudioEvent::Error(e));
            }
        }
    }
}
