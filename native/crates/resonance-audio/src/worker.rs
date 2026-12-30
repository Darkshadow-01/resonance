use crate::decode::TrackDecoder;
use crate::dsp::{DspChain, SignalPathReport};
use crate::engine::{AudioCommand, AudioConfig};
use crate::metrics::AtomicAudioMetrics;
use crate::resample::OptionalResampler;
use crate::ring_buffer::SpscPcmRing;
use resonance_domain::{AppError, AppResult, EqProfile, ErrorCode};
use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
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
    /// True once the decode thread knows no further track will be queued for this run.
    pub end_of_stream: AtomicBool,
    /// True while the control thread intentionally resets/refills the ring.
    flushing: AtomicBool,
    channels: usize,
    // Accessed exclusively by the single OS audio consumer thread.
    last_sample_l: UnsafeCell<f32>,
    last_sample_r: UnsafeCell<f32>,
}

// SAFETY: `ring` enforces SPSC atomics; metrics/state atomics are thread-safe; the two
// UnsafeCell last-sample fields are only accessed by the single OS audio consumer thread.
#[allow(unsafe_code)]
unsafe impl Sync for SharedRenderState {}

#[allow(unsafe_code)]
impl SharedRenderState {
    pub fn new(config: &AudioConfig) -> Self {
        let metrics = Arc::new(AtomicAudioMetrics::new());
        metrics
            .sample_rate_hz
            .store(config.output_sample_rate_hz, Ordering::Relaxed);
        Self {
            ring: SpscPcmRing::with_capacity(config.pcm_ring_samples),
            metrics,
            end_of_stream: AtomicBool::new(false),
            flushing: AtomicBool::new(false),
            channels: config.channels.max(1) as usize,
            last_sample_l: UnsafeCell::new(0.0),
            last_sample_r: UnsafeCell::new(0.0),
        }
    }

    /// Real-time OS audio pull callback.
    /// Zero allocations. Zero locks. Zero syscalls.
    #[inline]
    pub fn render_interleaved_f32(&self, out: &mut [f32]) -> usize {
        if !self.metrics.is_playing.load(Ordering::Acquire) {
            out.fill(0.0);
            return out.len();
        }
        let ch = self.channels;
        let read = self.ring.pop_slice(out);
        if read >= ch {
            // SAFETY: SPSC contract guarantees only the single OS audio callback thread
            // reaches this method, so these non-atomic fields are not shared concurrently.
            let last_l = unsafe { &mut *self.last_sample_l.get() };
            let last_r = unsafe { &mut *self.last_sample_r.get() };
            *last_l = out[read - ch];
            *last_r = if ch > 1 { out[read - ch + 1] } else { *last_l };
            let frames = (read / ch) as u64;
            self.metrics
                .position_frames
                .fetch_add(frames, Ordering::Relaxed);
        }

        if read < out.len() {
            // Terminal drain and intentional flush silence are not underruns.
            if !self.end_of_stream.load(Ordering::Acquire) && !self.flushing.load(Ordering::Acquire)
            {
                self.metrics.underrun_count.fetch_add(1, Ordering::Relaxed);
            }
            let remaining_frames = (out.len() - read) / ch;
            let fade_frames = remaining_frames.min(64);
            let last_l = unsafe { &mut *self.last_sample_l.get() };
            let last_r = unsafe { &mut *self.last_sample_r.get() };
            for f in 0..remaining_frames {
                let gain = if f < fade_frames && fade_frames > 0 {
                    1.0 - ((f + 1) as f32 / fade_frames as f32)
                } else {
                    0.0
                };
                let base = read + f * ch;
                if base < out.len() {
                    out[base] = *last_l * gain;
                }
                if ch > 1 && base + 1 < out.len() {
                    out[base + 1] = *last_r * gain;
                }
                for extra in 2..ch {
                    if base + extra < out.len() {
                        out[base + extra] = 0.0;
                    }
                }
            }
            *last_l = 0.0;
            *last_r = 0.0;
        }
        out.len()
    }
}

#[derive(Debug, Clone)]
pub enum AudioEvent {
    TrackStarted {
        signal_path: SignalPathReport,
        duration_ms: u64,
        token: u64,
    },
    /// Emitted at 80% progress or <= 15s remaining so shell can trigger `PreloadNext`.
    NeedGaplessNext {
        token: u64,
        track_id: String,
    },
    /// Emitted when playback crosses into a preloaded track's PCM.
    GaplessAdvanced {
        token: u64,
        track_id: String,
        signal_path: SignalPathReport,
        duration_ms: u64,
    },
    /// Emitted when an EQ profile change updates the active signal path mid-track.
    SignalPathChanged {
        signal_path: SignalPathReport,
        token: u64,
    },
    Ended {
        token: u64,
    },
    Error {
        error: AppError,
        token: u64,
    },
    SeekCompleted {
        token: u64,
    },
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
            .map_err(|e| {
                AppError::new(
                    ErrorCode::AudioOutput,
                    format!("spawn decode thread: {e}"),
                    false,
                )
            })?;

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

    pub fn command_sender(&self) -> Sender<AudioCommand> {
        self.cmd_tx.clone()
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

struct PreloadedTrack {
    decoder: TrackDecoder,
    replay_gain_linear: f32,
    track_id: String,
    token: u64,
}

/// Finished front decoder kept so an invalidated promotion can be rolled back
/// to the same playhead position if the queue changes before the boundary.
struct RetiredFront {
    decoder: TrackDecoder,
    replay_gain_linear: f32,
    track_id: String,
}

/// A decoded (or currently decoding) track segment in ring-buffer playback order.
/// The front segment is what the OS callback is currently rendering; later
/// segments were decoded ahead for gapless continuity.
struct Segment {
    track_id: String,
    signal_path: SignalPathReport,
    duration_ms: u64,
    duration_frames: u64,
    start_offset_frames: u64,
    output_frames: u64,
    complete: bool,
    token: u64,
}

fn duration_ms_for(decoder: &TrackDecoder) -> u64 {
    let sr = decoder.info.sample_rate_hz.max(1) as u64;
    decoder
        .info
        .duration_frames
        .map(|frames| frames.saturating_mul(1_000) / sr)
        .unwrap_or(0)
}

fn output_duration_frames(
    decoder: &TrackDecoder,
    resampler: &Option<OptionalResampler>,
    output_sample_rate_hz: u32,
) -> u64 {
    let frames = decoder.info.duration_frames.unwrap_or(0);
    if resampler.as_ref().is_some_and(OptionalResampler::is_active) {
        let src = u64::from(decoder.info.sample_rate_hz.max(1));
        frames.saturating_mul(u64::from(output_sample_rate_hz.max(1))) / src
    } else {
        frames
    }
}

fn build_signal_report(
    decoder: &TrackDecoder,
    resampler: &Option<OptionalResampler>,
    profile: &EqProfile,
    replay_gain_linear: f32,
    output_sample_rate_hz: u32,
) -> SignalPathReport {
    SignalPathReport {
        source_sample_rate_hz: decoder.info.sample_rate_hz,
        output_sample_rate_hz,
        resampling_active: resampler.as_ref().is_some_and(OptionalResampler::is_active),
        eq_profile_id: profile.id.clone(),
        eq_active: profile.enabled,
        replay_gain_db: if replay_gain_linear > 0.0 {
            20.0 * replay_gain_linear.log10()
        } else {
            0.0
        },
        limiter_engaged: false,
    }
}

/// Advances playback metadata/path once the atomic playhead has fully consumed
/// the buffered PCM of the front segment.
fn advance_playback_segments(
    segments: &mut VecDeque<Segment>,
    metrics: &AtomicAudioMetrics,
    event_tx: &Sender<AudioEvent>,
) {
    loop {
        if segments.len() < 2 {
            return;
        }
        let (boundary, token) = {
            let front = match segments.front() {
                Some(front) if front.complete => front,
                _ => return,
            };
            let boundary = front
                .start_offset_frames
                .saturating_add(front.output_frames);
            if metrics.position_frames.load(Ordering::Acquire) < boundary {
                return;
            }
            (boundary, front.token)
        };
        if metrics
            .position_frames
            .try_update(Ordering::AcqRel, Ordering::Acquire, |pos| {
                pos.checked_sub(boundary)
            })
            .is_err()
        {
            return;
        }
        segments.pop_front();
        let Some(next) = segments.front() else {
            return;
        };
        metrics
            .duration_frames
            .store(next.duration_frames, Ordering::Relaxed);
        let _ = event_tx.send(AudioEvent::GaplessAdvanced {
            token: token.max(next.token),
            track_id: next.track_id.clone(),
            signal_path: next.signal_path.clone(),
            duration_ms: next.duration_ms,
        });
    }
}

fn process_and_push(
    pcm: &mut [f32],
    dsp: &mut DspChain,
    render: &SharedRenderState,
    segments: &mut VecDeque<Segment>,
    config: &AudioConfig,
) {
    let channels = config.channels.max(1) as usize;
    let (pl, pr) = dsp.process_interleaved(pcm, channels);
    render.metrics.store_peaks(pl, pr);
    let pushed = render.ring.push_slice(pcm);
    if let Some(back) = segments.back_mut() {
        back.output_frames += (pushed / channels) as u64;
    }
    let buffered = (render.ring.available_read() / channels) as u64;
    render
        .metrics
        .buffered_frames
        .store(buffered, Ordering::Relaxed);
}

struct DecodeScratch {
    decoded: Vec<f32>,
    resampled: Vec<f32>,
}

impl DecodeScratch {
    fn new() -> Self {
        Self {
            decoded: Vec::with_capacity(8192),
            resampled: Vec::with_capacity(16384),
        }
    }
}

fn emit_signal_path_changed(
    segments: &VecDeque<Segment>,
    event_tx: &Sender<AudioEvent>,
    token: u64,
) {
    if let Some(front) = segments.front() {
        let _ = event_tx.send(AudioEvent::SignalPathChanged {
            signal_path: front.signal_path.clone(),
            token,
        });
    }
}

fn decode_active_chunk(
    decoder: &mut TrackDecoder,
    resampler: &mut Option<OptionalResampler>,
    dsp: &mut DspChain,
    render: &SharedRenderState,
    segments: &mut VecDeque<Segment>,
    scratch: &mut DecodeScratch,
    config: &AudioConfig,
) -> AppResult<bool> {
    scratch.decoded.clear();
    if !decoder.decode_next(&mut scratch.decoded)? {
        scratch.resampled.clear();
        if let Some(rs) = resampler.as_mut() {
            rs.flush_interleaved(&mut scratch.resampled)?;
        }
        if !scratch.resampled.is_empty() {
            process_and_push(&mut scratch.resampled, dsp, render, segments, config);
        }
        if let Some(back) = segments.back_mut() {
            back.complete = true;
        }
        return Ok(false);
    }
    if scratch.decoded.is_empty() {
        return Ok(true);
    }
    scratch.resampled.clear();
    match resampler.as_mut() {
        Some(rs) => rs.process_interleaved(&scratch.decoded, &mut scratch.resampled)?,
        None => scratch.resampled.extend_from_slice(&scratch.decoded),
    }
    if !scratch.resampled.is_empty() {
        process_and_push(&mut scratch.resampled, dsp, render, segments, config);
    }
    Ok(true)
}

/// Fills a small initial ring cushion while playback is paused/reset so the
/// first OS audio callback after start or seek never observes an empty ring
/// and reports a false underrun. Bounded so startup/seek does not decode the
/// whole stream synchronously.
fn prefill_ring(
    active: &mut Option<TrackDecoder>,
    resampler: &mut Option<OptionalResampler>,
    dsp: &mut DspChain,
    render: &SharedRenderState,
    segments: &mut VecDeque<Segment>,
    scratch: &mut DecodeScratch,
    config: &AudioConfig,
) -> AppResult<bool> {
    const PREFILL_SAMPLES: usize = 16 * 1024; // ~170 ms stereo @ 48 kHz
    while render.ring.available_read() < PREFILL_SAMPLES && render.ring.available_write() >= 8192 {
        let Some(decoder) = active.as_mut() else {
            break;
        };
        match decode_active_chunk(decoder, resampler, dsp, render, segments, scratch, config)? {
            true => {}
            false => return Ok(true),
        }
    }
    Ok(false)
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
    let mut next_slot: Option<PreloadedTrack> = None;
    let mut retired_front: Option<RetiredFront> = None;
    let mut active_replay_gain_linear = 1.0_f32;
    let mut active_token: u64 = 0;
    let mut active_queue_version: u64 = 0;
    let mut active_track_id = String::new();
    let mut segments: VecDeque<Segment> = VecDeque::new();
    let mut resampler = OptionalResampler::new(
        config.output_sample_rate_hz,
        config.output_sample_rate_hz,
        config.channels as usize,
    )
    .ok();
    let mut scratch = DecodeScratch::new();
    let mut requested_next = false;
    let mut active_eof = false;
    let mut awaiting_drain = false;
    // Delay pushing preloaded audio into the shared ring until the current track is
    // close enough that queue edits can still cancel the preload cleanly.
    let promote_window_frames = u64::from(config.output_sample_rate_hz) * 2;

    loop {
        // Drain all pending control commands promptly without starving ring fill.
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                AudioCommand::LoadActive {
                    source,
                    hint_ext,
                    replay_gain_linear,
                    autoplay,
                    token,
                    track_id,
                    start_position_ms,
                    queue_version,
                } => {
                    render.metrics.is_playing.store(false, Ordering::Release);
                    render.ring.reset();
                    render.end_of_stream.store(false, Ordering::Release);
                    awaiting_drain = false;
                    active_eof = false;
                    active_token = token;
                    active_queue_version = queue_version;
                    active_replay_gain_linear = replay_gain_linear;
                    next_slot = None;
                    retired_front = None;
                    requested_next = false;
                    segments.clear();
                    match TrackDecoder::open(source, hint_ext.as_deref()) {
                        Ok(mut dec) => {
                            let src_sr = dec.info.sample_rate_hz;
                            let dur_ms = duration_ms_for(&dec);
                            resampler = OptionalResampler::new(
                                src_sr,
                                config.output_sample_rate_hz,
                                dec.info.channels.max(1) as usize,
                            )
                            .ok();
                            let dur_frames = output_duration_frames(
                                &dec,
                                &resampler,
                                config.output_sample_rate_hz,
                            );
                            dsp.set_sample_rate(config.output_sample_rate_hz);
                            dsp.apply_profile(&current_profile, replay_gain_linear);
                            let start_frames = start_position_ms
                                .saturating_mul(u64::from(config.output_sample_rate_hz))
                                / 1_000;
                            let seek_error = if start_position_ms > 0 && dec.can_decoder_seek() {
                                dec.seek_ms(start_position_ms).err()
                            } else {
                                None
                            };
                            if let Some(err) = seek_error {
                                active = None;
                                let _ = event_tx.send(AudioEvent::Error { error: err, token });
                                continue;
                            }
                            render
                                .metrics
                                .duration_frames
                                .store(dur_frames, Ordering::Relaxed);
                            render
                                .metrics
                                .position_frames
                                .store(start_frames, Ordering::Relaxed);
                            let report = build_signal_report(
                                &dec,
                                &resampler,
                                &current_profile,
                                replay_gain_linear,
                                config.output_sample_rate_hz,
                            );
                            active_track_id = track_id.clone();
                            segments.push_back(Segment {
                                track_id,
                                signal_path: report.clone(),
                                duration_ms: dur_ms,
                                duration_frames: dur_frames,
                                start_offset_frames: start_frames,
                                output_frames: 0,
                                complete: false,
                                token,
                            });
                            active = Some(dec);
                            match prefill_ring(
                                &mut active,
                                &mut resampler,
                                &mut dsp,
                                &render,
                                &mut segments,
                                &mut scratch,
                                &config,
                            ) {
                                Ok(eof) => {
                                    active_eof = eof;
                                    if active_eof && next_slot.is_none() {
                                        render.end_of_stream.store(true, Ordering::Release);
                                    }
                                    render.metrics.is_playing.store(autoplay, Ordering::Release);
                                    let _ = event_tx.send(AudioEvent::TrackStarted {
                                        signal_path: report,
                                        duration_ms: dur_ms,
                                        token,
                                    });
                                }
                                Err(error) => {
                                    active = None;
                                    let _ = event_tx.send(AudioEvent::Error { error, token });
                                }
                            }
                        }
                        Err(e) => {
                            active = None;
                            let _ = event_tx.send(AudioEvent::Error { error: e, token });
                        }
                    }
                }
                AudioCommand::PreloadNext {
                    source,
                    hint_ext,
                    replay_gain_linear,
                    token,
                    track_id,
                    queue_version,
                } => {
                    if token != active_token
                        || queue_version != active_queue_version
                        || active.is_none()
                    {
                        continue;
                    }
                    match TrackDecoder::open(source, hint_ext.as_deref()) {
                        Ok(dec) => {
                            next_slot = Some(PreloadedTrack {
                                decoder: dec,
                                replay_gain_linear,
                                track_id,
                                token,
                            });
                            if awaiting_drain {
                                awaiting_drain = false;
                                render.end_of_stream.store(false, Ordering::Release);
                            }
                        }
                        Err(_) => {
                            next_slot = None;
                        }
                    }
                }
                AudioCommand::InvalidatePreload {
                    token,
                    queue_version,
                } => {
                    if token == active_token {
                        active_queue_version = queue_version;
                        next_slot = None;
                        requested_next = false;
                        let stale_promoted = segments.len() > 1
                            && retired_front.as_ref().is_some_and(|retired| {
                                segments
                                    .front()
                                    .is_some_and(|front| front.track_id == retired.track_id)
                            });
                        if stale_promoted {
                            if let Some(mut retired) = retired_front.take() {
                                let pos_frames =
                                    render.metrics.position_frames.load(Ordering::Acquire);
                                let target_ms = pos_frames.saturating_mul(1_000)
                                    / u64::from(config.output_sample_rate_hz.max(1));
                                if let Err(error) = retired.decoder.seek_ms(target_ms) {
                                    let _ = event_tx.send(AudioEvent::Error {
                                        error,
                                        token: active_token,
                                    });
                                } else {
                                    let was_playing =
                                        render.metrics.is_playing.load(Ordering::Acquire);
                                    render.flushing.store(true, Ordering::Release);
                                    render.metrics.is_playing.store(false, Ordering::Release);
                                    render.ring.reset();
                                    render.end_of_stream.store(false, Ordering::Release);
                                    awaiting_drain = false;
                                    active_eof = false;
                                    segments.truncate(1);
                                    if let Some(front) = segments.front_mut() {
                                        front.start_offset_frames = pos_frames;
                                        front.output_frames = 0;
                                        front.complete = false;
                                        render
                                            .metrics
                                            .duration_frames
                                            .store(front.duration_frames, Ordering::Relaxed);
                                    }
                                    resampler = OptionalResampler::new(
                                        retired.decoder.info.sample_rate_hz,
                                        config.output_sample_rate_hz,
                                        retired.decoder.info.channels.max(1) as usize,
                                    )
                                    .ok();
                                    dsp.apply_profile(&current_profile, retired.replay_gain_linear);
                                    active_replay_gain_linear = retired.replay_gain_linear;
                                    active = Some(retired.decoder);
                                    active_track_id = retired.track_id;
                                    render
                                        .metrics
                                        .position_frames
                                        .store(pos_frames, Ordering::Relaxed);
                                    render.metrics.buffered_frames.store(0, Ordering::Relaxed);
                                    // Refill synchronously so the callback never observes the reset ring.
                                    match prefill_ring(
                                        &mut active,
                                        &mut resampler,
                                        &mut dsp,
                                        &render,
                                        &mut segments,
                                        &mut scratch,
                                        &config,
                                    ) {
                                        Ok(eof) => {
                                            active_eof = eof;
                                            render
                                                .metrics
                                                .is_playing
                                                .store(was_playing, Ordering::Release);
                                        }
                                        Err(error) => {
                                            let _ = event_tx.send(AudioEvent::Error {
                                                error,
                                                token: active_token,
                                            });
                                            active = None;
                                            render
                                                .metrics
                                                .is_playing
                                                .store(false, Ordering::Release);
                                        }
                                    }
                                    render.flushing.store(false, Ordering::Release);
                                }
                            }
                        }
                    }
                }
                AudioCommand::Unload { token } => {
                    render.metrics.is_playing.store(false, Ordering::Release);
                    render.ring.reset();
                    render.end_of_stream.store(false, Ordering::Release);
                    active = None;
                    next_slot = None;
                    retired_front = None;
                    segments.clear();
                    awaiting_drain = false;
                    active_eof = false;
                    requested_next = false;
                    active_token = token;
                    active_queue_version = 0;
                    active_track_id.clear();
                    render.metrics.position_frames.store(0, Ordering::Relaxed);
                    render.metrics.duration_frames.store(0, Ordering::Relaxed);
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
                        render.end_of_stream.store(false, Ordering::Release);
                        awaiting_drain = false;
                        active_eof = false;
                        retired_front = None;
                        if let Some(rs) = resampler.as_mut() {
                            rs.reset();
                        }
                        if let Err(e) = dec.seek_ms(target_ms) {
                            let _ = event_tx.send(AudioEvent::Error {
                                error: e,
                                token: active_token,
                            });
                            render
                                .metrics
                                .is_playing
                                .store(was_playing, Ordering::Release);
                        } else {
                            let frame = (target_ms
                                .saturating_mul(u64::from(config.output_sample_rate_hz)))
                                / 1_000;
                            render
                                .metrics
                                .position_frames
                                .store(frame, Ordering::Relaxed);
                            if let Some(front) = segments.front_mut() {
                                front.start_offset_frames = frame;
                                front.output_frames = 0;
                                front.complete = false;
                            }
                            match prefill_ring(
                                &mut active,
                                &mut resampler,
                                &mut dsp,
                                &render,
                                &mut segments,
                                &mut scratch,
                                &config,
                            ) {
                                Ok(eof) => {
                                    active_eof = eof;
                                    if active_eof && next_slot.is_none() {
                                        render.end_of_stream.store(true, Ordering::Release);
                                    }
                                    let _ = event_tx.send(AudioEvent::SeekCompleted {
                                        token: active_token,
                                    });
                                    render
                                        .metrics
                                        .is_playing
                                        .store(was_playing, Ordering::Release);
                                }
                                Err(error) => {
                                    let _ = event_tx.send(AudioEvent::Error {
                                        error,
                                        token: active_token,
                                    });
                                    active = None;
                                    render.metrics.is_playing.store(false, Ordering::Release);
                                }
                            }
                        }
                    }
                }
                AudioCommand::ApplyEq { profile } => {
                    current_profile = profile;
                    dsp.apply_profile(&current_profile, active_replay_gain_linear);
                    for segment in &mut segments {
                        segment.signal_path.eq_profile_id = current_profile.id.clone();
                        segment.signal_path.eq_active = current_profile.enabled;
                    }
                    emit_signal_path_changed(&segments, &event_tx, active_token);
                }
                AudioCommand::SetReplayGain { linear_gain } => {
                    active_replay_gain_linear = linear_gain;
                    dsp.apply_profile(&current_profile, linear_gain);
                    let replay_gain_db = if linear_gain > 0.0 {
                        20.0 * linear_gain.log10()
                    } else {
                        0.0
                    };
                    for segment in &mut segments {
                        segment.signal_path.replay_gain_db = replay_gain_db;
                    }
                    emit_signal_path_changed(&segments, &event_tx, active_token);
                }
                AudioCommand::Clear => {
                    render.metrics.is_playing.store(false, Ordering::Release);
                    render.ring.reset();
                    return;
                }
            }
        }

        advance_playback_segments(&mut segments, &render.metrics, &event_tx);
        if segments.len() == 1 {
            if let Some(front) = segments.front() {
                if retired_front
                    .as_ref()
                    .is_some_and(|retired| retired.track_id != front.track_id)
                {
                    retired_front = None;
                }
            }
        }

        // Trigger dual-slot preload at 80% progress or <= 15 s remaining. Re-arms
        // after queue invalidation so a new successor is requested immediately.
        if !requested_next {
            if let Some(dec) = active.as_ref() {
                if let Some(total) = dec.info.duration_frames {
                    let pos = render.metrics.position_frames.load(Ordering::Relaxed);
                    let remaining_frames = total.saturating_sub(pos);
                    let threshold_15s = u64::from(dec.info.sample_rate_hz) * 15;
                    if pos * 100 >= total * 80 || remaining_frames <= threshold_15s {
                        requested_next = true;
                        let _ = event_tx.send(AudioEvent::NeedGaplessNext {
                            token: active_token,
                            track_id: active_track_id.clone(),
                        });
                    }
                }
            }
        }

        if awaiting_drain {
            if active_eof && next_slot.is_some() {
                awaiting_drain = false;
                render.end_of_stream.store(false, Ordering::Release);
            } else if render.ring.available_read() == 0 {
                awaiting_drain = false;
                active_eof = false;
                active = None;
                render.metrics.is_playing.store(false, Ordering::Release);
                let _ = event_tx.send(AudioEvent::Ended {
                    token: active_token,
                });
                continue;
            } else {
                thread::sleep(Duration::from_millis(8));
                continue;
            }
        }

        if active_eof {
            if segments.len() > 1 {
                // An earlier track is still the playback front; wait for it to cross.
                thread::sleep(Duration::from_millis(8));
                continue;
            }
            let remaining = segments
                .front()
                .map(|front| {
                    let boundary = front
                        .start_offset_frames
                        .saturating_add(front.output_frames);
                    boundary.saturating_sub(render.metrics.position_frames.load(Ordering::Relaxed))
                })
                .unwrap_or(0);
            if next_slot.is_some() && remaining <= promote_window_frames {
                if let Some(next) = next_slot.take() {
                    let previous_track_id = std::mem::take(&mut active_track_id);
                    if let Some(decoder) = active.take() {
                        retired_front = Some(RetiredFront {
                            decoder,
                            replay_gain_linear: active_replay_gain_linear,
                            track_id: previous_track_id,
                        });
                    }
                    let src_sr = next.decoder.info.sample_rate_hz;
                    let dur_ms = duration_ms_for(&next.decoder);
                    resampler = OptionalResampler::new(
                        src_sr,
                        config.output_sample_rate_hz,
                        next.decoder.info.channels.max(1) as usize,
                    )
                    .ok();
                    let dur_frames = output_duration_frames(
                        &next.decoder,
                        &resampler,
                        config.output_sample_rate_hz,
                    );
                    dsp.apply_profile(&current_profile, next.replay_gain_linear);
                    let report = build_signal_report(
                        &next.decoder,
                        &resampler,
                        &current_profile,
                        next.replay_gain_linear,
                        config.output_sample_rate_hz,
                    );
                    active_track_id = next.track_id.clone();
                    active_replay_gain_linear = next.replay_gain_linear;
                    segments.push_back(Segment {
                        track_id: next.track_id,
                        signal_path: report,
                        duration_ms: dur_ms,
                        duration_frames: dur_frames,
                        start_offset_frames: 0,
                        output_frames: 0,
                        complete: false,
                        token: next.token,
                    });
                    active = Some(next.decoder);
                    active_eof = false;
                    requested_next = false;
                }
                continue;
            }
            if next_slot.is_none() {
                // Keep playing state until the audio callback drains buffered PCM.
                awaiting_drain = true;
                render.end_of_stream.store(true, Ordering::Release);
            }
            thread::sleep(Duration::from_millis(8));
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

        match decode_active_chunk(
            dec,
            &mut resampler,
            &mut dsp,
            &render,
            &mut segments,
            &mut scratch,
            &config,
        ) {
            Ok(true) => {}
            Ok(false) => {
                active_eof = true;
            }
            Err(error) => {
                let _ = event_tx.send(AudioEvent::Error {
                    error,
                    token: active_token,
                });
                active = None;
                active_eof = false;
                render.metrics.is_playing.store(false, Ordering::Release);
            }
        }
    }
}
