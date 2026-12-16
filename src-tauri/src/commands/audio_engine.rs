//! The Tauri surface over the native audio engine (slice 19f-d-1).
//!
//! The engine of ADR-0005 is a Rust library that owns a thread, a ring of device
//! samples and a sound card; this module is how the app reaches it. Nothing here
//! decides anything about audio — the engine already made those decisions and its
//! tests measure them — so the whole module is three translations and one timer:
//!
//! - **Commands in.** Each verb becomes a command. The blocking ones (`start`,
//!   `load`, `queue_next` — a device open, two network round trips) are handed to
//!   the runtime's **blocking pool**, because a Tauri command body runs on the
//!   async runtime even when the function is not `async`, and a `load` that
//!   blocked an async worker for a network round trip would be exactly the thing
//!   the pool exists for. The cheap ones (a channel send, an atomic store) do not
//!   pay for it.
//! - **Events out.** The engine already publishes its progress as **atomics**
//!   ([`Engine::state`], `position_seconds`, `track_generation`, `underruns`),
//!   which is what decides the mechanism: reading them costs one atomic load and
//!   takes no lock, so a **reporter thread polls** at a fixed cadence and emits
//!   when something changed, rather than making the engine thread call into the
//!   app. The engine thread must never wait on the webview, and this is how that
//!   stays true. Event names are kebab-case like `sync-progress`, and the
//!   decisions about *when* to emit are a pure function ([`reports`]) so they are
//!   testable without a device, an app handle or a thread.
//! - **Errors through.** A device that cannot be opened is returned to the caller
//!   instead of starting an engine that plays silence; that error is what lets the
//!   app fall back to the HTML controller (19f-d-3). The engine's errors keep
//!   their stage on the way out: a fetch failure is [`AppError::Network`], a
//!   format this build cannot decode is [`AppError::Playback`], and the rest are
//!   `System` with the engine's own message.
//!
//! The engine is optional state: every command that needs it says so with an
//! error rather than panicking when it is not running (the engine is started
//! lazily by the controller), and `audio_engine_start` is idempotent so a second
//! call returns the device already open.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::audio::dsp::{ReplayGainSettings, Transition};
use crate::audio::engine::{BufferProfile, Engine, EngineError, EngineState, TrackInfo};
use crate::audio::output::{
    list_output_devices, AudioOutput, CpalOutput, DeviceConfig, OutputDeviceMetadata,
};
use crate::auth::AuthState;
use crate::db::DbState;
use crate::error::{AppError, AppResult};
use resonance_core::track::TrackHandle;

/// The engine produced audio and its status moved.
pub const EVENT_PROGRESS: &str = "audio-progress";
/// The engine's state changed (`playing` seems `playing` to a subscriber).
pub const EVENT_STATE: &str = "audio-state";
/// A different track is playing: the gapless seam or the end of a crossfade.
pub const EVENT_TRACK_CHANGE: &str = "audio-track-change";
/// The track reached its end and the ring drained.
pub const EVENT_ENDED: &str = "audio-ended";

/// How often the reporter looks at the engine's status.
///
/// Five times a second, which is the cadence the webview `<audio>` element's own
/// `timeupdate` runs at — so a progress bar built for that already looks right —
/// and cheap enough to be free: the read is five relaxed atomic loads.
const REPORT_INTERVAL: Duration = Duration::from_millis(200);

/// A track's length as the engine reports an unknown one, mirroring the engine's
/// own sentinel. Kept here so the comparison in [`Snapshot`] has one spelling.
const UNKNOWN_MS: u64 = u64::MAX;

// ---------------------------------------------------------------------------
// The engine, as app state
// ---------------------------------------------------------------------------

/// What the app holds once the engine is running.
struct Running {
    engine: Arc<Engine>,
    /// Set to stop the reporter thread.
    stop: Arc<AtomicBool>,
}

/// The engine plus its reporter, as managed Tauri state.
///
/// `None` until `audio_engine_start` has opened a device. Every accessor returns
/// an error when it is `None` — a command arriving before the controller started
/// the engine is a caller mistake to report, not a panic in an app.
pub struct AudioEngineState {
    inner: Mutex<Option<Running>>,
    /// Serializes `audio_engine_start` and `set_audio_output_device` in the
    /// command handler so overlapping switches cannot interleave stream teardown.
    switch_lock: Arc<tokio::sync::Mutex<()>>,
    /// Launch fallback notice when a previously saved device was unavailable.
    fallback_notice: Mutex<Option<String>>,
    /// Preferred jitter buffer profile used when starting or adjusting streams.
    buffer_profile: Mutex<BufferProfile>,
}

impl Default for AudioEngineState {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioEngineState {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
            switch_lock: Arc::new(tokio::sync::Mutex::new(())),
            fallback_notice: Mutex::new(None),
            buffer_profile: Mutex::new(BufferProfile::Standard),
        }
    }

    pub fn set_buffer_profile_pref(&self, profile: BufferProfile) {
        let mut guard = self
            .buffer_profile
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        *guard = profile;
    }

    pub fn buffer_profile_pref(&self) -> BufferProfile {
        *self
            .buffer_profile
            .lock()
            .unwrap_or_else(|err| err.into_inner())
    }

    /// The running engine, if there is one.
    fn engine(&self) -> Option<Arc<Engine>> {
        self.lock()
            .as_ref()
            .map(|running| Arc::clone(&running.engine))
    }

    pub fn set_fallback_notice(&self, notice: Option<String>) {
        let mut guard = self
            .fallback_notice
            .lock()
            .unwrap_or_else(|err| err.into_inner());
        *guard = notice;
    }

    pub fn fallback_notice(&self) -> Option<String> {
        self.fallback_notice
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    /// Snapshot of the active output device when the engine is running.
    pub fn device_payload(&self) -> Option<AudioDevicePayload> {
        let notice = self.fallback_notice();
        self.engine()
            .map(|engine| AudioDevicePayload::from_engine(&engine, notice))
    }

    /// The running engine, or an error naming why there is none.
    fn engine_or_err(&self) -> AppResult<Arc<Engine>> {
        self.engine()
            .ok_or_else(|| AppError::System("the audio engine is not running".to_string()))
    }

    /// Install a freshly started engine, stopping a reporter that was already there.
    ///
    /// Replacing rather than refusing, so a caller that raced two `start`s gets one
    /// engine and no orphaned device — and the old device is released as soon as its
    /// reporter notices (one interval), which is the only cost of not joining here.
    fn set(&self, running: Running) {
        let mut guard = self.lock();
        if let Some(old) = guard.replace(running) {
            old.stop.store(true, Ordering::Relaxed);
        }
    }

    /// Stop the engine and its reporter, returning whether anything was running.
    fn shutdown(&self) -> bool {
        let stopped = self.lock().take();
        match stopped {
            Some(running) => {
                running.stop.store(true, Ordering::Relaxed);
                true
            }
            None => false,
        }
    }

    /// One lock, poisoned or not: a panic in another thread must not turn "the
    /// engine is not running" into "the app cannot play audio at all".
    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Running>> {
        self.inner.lock().unwrap_or_else(|err| err.into_inner())
    }
}

// ---------------------------------------------------------------------------
// Payloads
// ---------------------------------------------------------------------------

/// What device the engine is on, and at what shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevicePayload {
    pub id: Option<String>,
    pub name: Option<String>,
    pub host: Option<String>,
    pub is_default: bool,
    pub shared_mode: bool,
    /// Frames per second the device runs at — not the track's rate.
    pub sample_rate: u32,
    /// Interleaved channels the device expects.
    pub channels: usize,
    pub min_buffer_frames: Option<u32>,
    pub max_buffer_frames: Option<u32>,
    pub fallback_notice: Option<String>,
}

impl AudioDevicePayload {
    pub fn from_parts(
        device: DeviceConfig,
        meta: OutputDeviceMetadata,
        fallback_notice: Option<String>,
    ) -> Self {
        Self {
            id: meta.id,
            name: Some(meta.name),
            host: Some(meta.host),
            is_default: meta.is_default,
            shared_mode: meta.shared_mode,
            sample_rate: device.sample_rate,
            channels: device.channels,
            min_buffer_frames: meta.buffer_size.min_frames,
            max_buffer_frames: meta.buffer_size.max_frames,
            fallback_notice,
        }
    }

    pub fn from_engine(engine: &Engine, fallback_notice: Option<String>) -> Self {
        Self::from_parts(
            engine.device_config(),
            engine.device_metadata(),
            fallback_notice,
        )
    }
}

impl From<DeviceConfig> for AudioDevicePayload {
    fn from(device: DeviceConfig) -> Self {
        Self {
            id: None,
            name: None,
            host: None,
            is_default: true,
            shared_mode: false,
            sample_rate: device.sample_rate,
            channels: device.channels,
            min_buffer_frames: None,
            max_buffer_frames: None,
            fallback_notice: None,
        }
    }
}

/// What the engine learned about a track it opened.
///
/// `gain_db` is the gain **actually applied**, after the preamp and after clip
/// prevention pulled anything back — reported rather than recomputed in TS, since
/// the clip-prevention ceiling depends on the peak the server supplied.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrackPayload {
    pub sample_rate: u32,
    pub channels: usize,
    /// The codec the decoder actually used, e.g. `"flac"`.
    pub codec: &'static str,
    /// Bits per source sample, when the container declares it.
    pub bits_per_sample: Option<u32>,
    pub duration_seconds: Option<f64>,
    pub device: AudioDevicePayload,
    pub gain_db: f32,
    pub channel_transform: Option<String>,
}

impl AudioTrackPayload {
    pub fn from_track_and_engine(
        info: TrackInfo,
        engine: &Engine,
        fallback_notice: Option<String>,
    ) -> Self {
        Self {
            sample_rate: info.sample_rate,
            channels: info.channels,
            codec: info.codec,
            bits_per_sample: info.bits_per_sample,
            duration_seconds: info.duration_seconds,
            device: AudioDevicePayload::from_engine(engine, fallback_notice),
            gain_db: info.gain_db,
            channel_transform: info.channel_transform.label(),
        }
    }
}

impl From<TrackInfo> for AudioTrackPayload {
    fn from(info: TrackInfo) -> Self {
        Self {
            sample_rate: info.sample_rate,
            channels: info.channels,
            codec: info.codec,
            bits_per_sample: info.bits_per_sample,
            duration_seconds: info.duration_seconds,
            device: info.device.into(),
            gain_db: info.gain_db,
            channel_transform: info.channel_transform.label(),
        }
    }
}

/// The engine's whole visible state, for a poll as well as for the events.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioStatusPayload {
    /// `idle` | `loading` | `ready` | `playing` | `paused` | `ended` | `failed`.
    pub state: &'static str,
    pub position_seconds: f64,
    /// `null` when the container declares no length — a stream can.
    pub duration_seconds: Option<f64>,
    /// Moves on *every* track change, including the ones the caller did not ask
    /// for: a gapless seam or the end of a crossfade. This is the transition
    /// signal, since the state stays `playing` across both.
    pub track_generation: u64,
    /// Short reads since the engine started, counted by the producer itself.
    pub underruns: u64,
    /// Whether a next track is already queued, so a caller knows to queue another.
    pub has_next: bool,
    pub buffer_profile: &'static str,
    pub buffer_target_ms: u32,
    pub ring_capacity_frames: usize,
    pub ring_available_frames: usize,
    pub ring_occupancy_pct: u8,
    pub stream_errors: u64,
}

/// A progress tick. The generation travels with it so a listener can ignore ticks
/// that belong to the track it just left.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioProgressPayload {
    pub position_seconds: f64,
    pub duration_seconds: Option<f64>,
    pub track_generation: u64,
}

/// A track change, in the only form the outside world can see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioTrackChangePayload {
    pub track_generation: u64,
    pub duration_seconds: Option<f64>,
}

/// The caller's ReplayGain decision, as the engine wants it.
///
/// Every field defaults, so the frontend can send only what it knows: a track with
/// no tags sends nothing and plays unchanged.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayGainArgs {
    #[serde(default)]
    pub gain_db: f32,
    #[serde(default)]
    pub preamp_db: f32,
    #[serde(default)]
    pub peak: Option<f32>,
    #[serde(default)]
    pub prevent_clip: bool,
}

impl From<ReplayGainArgs> for ReplayGainSettings {
    fn from(args: ReplayGainArgs) -> Self {
        Self {
            gain_db: args.gain_db,
            preamp_db: args.preamp_db,
            peak: args.peak,
            prevent_clip: args.prevent_clip,
        }
    }
}

/// The engine's state as a name. Lowercase, because it is a token the frontend
/// compares, not copy it prints.
fn state_name(state: EngineState) -> &'static str {
    match state {
        EngineState::Idle => "idle",
        EngineState::Loading => "loading",
        EngineState::Ready => "ready",
        EngineState::Playing => "playing",
        EngineState::Paused => "paused",
        EngineState::Ended => "ended",
        EngineState::Failed => "failed",
    }
}

/// The caller's transition name, as the engine's decision.
///
/// An unknown name is an error rather than a default, for the same reason the
/// engine refuses a hard cut at a seam: "saying so beats guessing" applies to the
/// wire as much as to the queue.
fn parse_transition(name: &str) -> AppResult<Transition> {
    match name {
        "gapless" => Ok(Transition::Gapless),
        "crossfade" => Ok(Transition::Crossfade),
        "hardCut" | "hard-cut" | "hardcut" => Ok(Transition::HardCut),
        other => Err(AppError::System(format!(
            "unknown transition `{other}`: expected gapless, crossfade or hardCut"
        ))),
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Keep the engine's stage on the way out.
///
/// The distinction is not decoration: the frontend treats a network failure as
/// retryable (the queue holds) and a format failure as terminal for that track,
/// which is the same split slice 14 introduced for the webview path.
fn engine_error(err: EngineError) -> AppError {
    match &err {
        EngineError::Source(_) => AppError::Network(err.to_string()),
        EngineError::Decode(_) => AppError::Playback(err.to_string()),
        EngineError::Mix(_) | EngineError::Resample(_) => AppError::Playback(err.to_string()),
        _ => AppError::System(err.to_string()),
    }
}

/// A blocking pool task that vanished (a panic in it).
fn join_error(err: tauri::Error) -> AppError {
    AppError::System(format!("the audio engine task failed: {err}"))
}

// ---------------------------------------------------------------------------
// The reporter
// ---------------------------------------------------------------------------

/// What the reporter last saw, so an event is sent when something moved rather
/// than on every tick.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Snapshot {
    state: Option<EngineState>,
    track_generation: u64,
    position_ms: u64,
    duration_ms: u64,
}

impl Default for Snapshot {
    /// "Nothing seen yet": no state, and an *unknown* length rather than a zero
    /// one — so the first look reads as a state change and not as a duration that
    /// jumped from zero to a track's real length.
    fn default() -> Self {
        Self {
            state: None,
            track_generation: 0,
            position_ms: 0,
            duration_ms: UNKNOWN_MS,
        }
    }
}

impl Snapshot {
    fn read(engine: &Engine) -> Self {
        Self {
            state: Some(engine.state()),
            track_generation: engine.track_generation(),
            position_ms: (engine.position_seconds() * 1000.0).round() as u64,
            duration_ms: engine
                .duration_seconds()
                .map_or(UNKNOWN_MS, |seconds| (seconds * 1000.0).round() as u64),
        }
    }
}

/// Which events a change from `prev` to `now` is worth.
///
/// Pure on purpose: the interesting part of the reporter — that a seam and a
/// crossfade report the *same* way, that `ended` fires once, that a tick that
/// changed nothing sends nothing — is decided here and tested without a device,
/// an app handle or a sleeping thread.
fn reports(prev: &Snapshot, now: &Snapshot) -> Vec<Report> {
    let mut out = Vec::new();
    if now.track_generation != prev.track_generation {
        // The track change, whether the caller asked for it (a load) or not (a
        // gapless seam, or the end of a crossfade).
        out.push(Report::TrackChange);
    }
    if now.state != prev.state {
        out.push(Report::State);
    }
    if now.state == Some(EngineState::Ended) && prev.state != Some(EngineState::Ended) {
        out.push(Report::Ended);
    }
    if now.position_ms != prev.position_ms || now.duration_ms != prev.duration_ms {
        out.push(Report::Progress);
    }
    out
}

/// One event the reporter decided to send.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Report {
    Progress,
    State,
    TrackChange,
    Ended,
}

/// Poll the engine's status and emit what changed.
///
/// A dead listener must never matter: an `emit` that fails is dropped, exactly as
/// `sync-progress` treats it, because the audio is not a response to the webview.
fn report_loop(app: AppHandle, engine: Arc<Engine>, stop: Arc<AtomicBool>) {
    let mut prev = Snapshot::default();
    while !stop.load(Ordering::Relaxed) {
        thread::sleep(REPORT_INTERVAL);
        let now = Snapshot::read(&engine);
        for report in reports(&prev, &now) {
            let _ = match report {
                Report::Progress => app.emit(EVENT_PROGRESS, progress_payload(&engine)),
                Report::State => app.emit(EVENT_STATE, status_payload(&engine)),
                Report::TrackChange => app.emit(EVENT_TRACK_CHANGE, track_change_payload(&engine)),
                Report::Ended => app.emit(EVENT_ENDED, ()),
            };
        }
        prev = now;
    }
}

fn status_payload(engine: &Engine) -> AudioStatusPayload {
    let health = engine.buffer_health();
    AudioStatusPayload {
        state: state_name(engine.state()),
        position_seconds: engine.position_seconds(),
        duration_seconds: engine.duration_seconds(),
        track_generation: engine.track_generation(),
        underruns: health.underruns,
        has_next: engine.has_next(),
        buffer_profile: health.buffer_profile.as_str(),
        buffer_target_ms: health.buffer_target_ms,
        ring_capacity_frames: health.ring_capacity_frames,
        ring_available_frames: health.ring_available_frames,
        ring_occupancy_pct: health.ring_occupancy_pct,
        stream_errors: health.stream_errors,
    }
}

fn progress_payload(engine: &Engine) -> AudioProgressPayload {
    AudioProgressPayload {
        position_seconds: engine.position_seconds(),
        duration_seconds: engine.duration_seconds(),
        track_generation: engine.track_generation(),
    }
}

fn track_change_payload(engine: &Engine) -> AudioTrackChangePayload {
    AudioTrackChangePayload {
        track_generation: engine.track_generation(),
        duration_seconds: engine.duration_seconds(),
    }
}

/// Start the reporter thread, **detached**.
///
/// Its handle is deliberately not kept: a shutdown signals it and moves on, and
/// joining would block the caller for up to one interval to reclaim a thread that
/// would have exited anyway. What the delay costs instead is the device — the
/// engine thread ends when its commands' sender drops, which happens when the
/// reporter's `Arc<Engine>` goes with it, so a replaced engine keeps its stream
/// for one interval at most.
fn spawn_reporter(app: AppHandle, engine: Arc<Engine>, stop: Arc<AtomicBool>) {
    let _ = thread::Builder::new()
        .name("resonance-audio-report".to_string())
        .spawn(move || report_loop(app, engine, stop));
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

fn normalize_device_target(device_id: Option<String>) -> Option<String> {
    device_id
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"))
}

/// Open the output device and start the engine. Idempotent.
///
/// The device is opened **on the engine thread** (a cpal stream must be created
/// and dropped on one thread) and the open's result is waited for here, so a
/// machine with no usable device gets an error instead of an engine that plays
/// nothing — which is what the app's fallback to the HTML controller is built on.
#[tauri::command]
pub async fn audio_engine_start(
    app: AppHandle,
    state: State<'_, AudioEngineState>,
    db_state: State<'_, DbState>,
) -> AppResult<AudioDevicePayload> {
    let _guard = state.switch_lock.lock().await;
    if let Some(payload) = state.device_payload() {
        return Ok(payload);
    }
    let pref = resonance_core::queries::get_audio_output_preference(db_state.inner())
        .await
        .ok()
        .flatten();
    let pref_id = pref.as_ref().and_then(|p| p.device_id.clone());
    let pref_name = pref.as_ref().and_then(|p| p.device_name.clone());

    let buffer_profile = state.buffer_profile_pref();
    let started = tauri::async_runtime::spawn_blocking(move || {
        let runtime = tauri::async_runtime::handle().inner().clone();
        let notice_slot = Arc::new(Mutex::new(None::<String>));
        let notice_writer = Arc::clone(&notice_slot);
        let engine = Arc::new(
            Engine::start_with_profile(runtime, buffer_profile, move || {
                let (output, notice) =
                    CpalOutput::open_with_preference(pref_id.as_deref(), pref_name.as_deref())?;
                if let Ok(mut guard) = notice_writer.lock() {
                    *guard = notice;
                }
                Ok(Box::new(output))
            })
            .map_err(engine_error)?,
        );
        let fallback_notice = notice_slot
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take();
        let stop = Arc::new(AtomicBool::new(false));
        spawn_reporter(app, Arc::clone(&engine), Arc::clone(&stop));
        Ok::<_, AppError>((Running { engine, stop }, fallback_notice))
    })
    .await
    .map_err(join_error)?;
    let (running, fallback_notice) = started?;
    state.set_fallback_notice(fallback_notice.clone());
    let device = AudioDevicePayload::from_engine(&running.engine, fallback_notice);
    state.set(running);
    Ok(device)
}

/// Switch the native audio output device without dropping the active decode
/// pipeline. Serialized by `switch_lock` in the command handler; opens the new
/// output before tearing down the old one and rolls back if opening or starting
/// the replacement fails.
#[tauri::command]
pub async fn set_audio_output_device(
    state: State<'_, AudioEngineState>,
    db_state: State<'_, DbState>,
    device_id: Option<String>,
) -> AppResult<AudioDevicePayload> {
    let _guard = state.switch_lock.lock().await;
    let target_id = normalize_device_target(device_id);

    let target_for_lookup = target_id.clone();
    let devices = tauri::async_runtime::spawn_blocking(list_output_devices)
        .await
        .map_err(join_error)?
        .map_err(|err| engine_error(EngineError::Output(err)))?;

    let matched = if let Some(ref wanted_id) = target_for_lookup {
        devices.iter().find(|d| &d.id == wanted_id).cloned()
    } else {
        devices.iter().find(|d| d.is_default).cloned()
    };

    if target_for_lookup.is_some() && matched.is_none() {
        return Err(AppError::System(
            "Selected output device is no longer connected".to_string(),
        ));
    }

    let target_name = matched.as_ref().map(|d| d.name.clone());

    if let Some(engine) = state.engine() {
        let current_meta = engine.device_metadata();
        let already_active = match (&target_id, &current_meta.id) {
            (None, _) => current_meta.is_default,
            (Some(wanted), Some(active)) => wanted == active,
            (Some(_), None) => false,
        };

        if already_active {
            let (persist_id, persist_name) = if target_id.is_some() {
                (
                    current_meta.id.clone().or(target_id),
                    Some(current_meta.name.clone()).or(target_name),
                )
            } else {
                (None, None)
            };
            resonance_core::queries::save_audio_output_preference(
                persist_id,
                persist_name,
                db_state.inner(),
            )
            .await?;
            state.set_fallback_notice(None);
            return Ok(AudioDevicePayload::from_engine(&engine, None));
        }

        let open_id = target_id.clone();
        let open_name = target_name.clone();
        let engine_for_switch = Arc::clone(&engine);
        let (device_cfg, metadata) = tauri::async_runtime::spawn_blocking(move || {
            engine_for_switch.switch_output_with(move || {
                let output = CpalOutput::open_target(open_id.as_deref(), open_name.as_deref())?;
                Ok(Box::new(output))
            })
        })
        .await
        .map_err(join_error)?
        .map_err(engine_error)?;

        let (persist_id, persist_name) = if target_id.is_some() {
            (
                metadata.id.clone().or(target_id),
                Some(metadata.name.clone()).or(target_name),
            )
        } else {
            (None, None)
        };
        resonance_core::queries::save_audio_output_preference(
            persist_id,
            persist_name,
            db_state.inner(),
        )
        .await?;
        state.set_fallback_notice(None);
        return Ok(AudioDevicePayload::from_parts(device_cfg, metadata, None));
    }

    let probe_id = target_id.clone();
    let probe_name = target_name.clone();
    let (device_cfg, metadata) = tauri::async_runtime::spawn_blocking(move || {
        let output = CpalOutput::open_target(probe_id.as_deref(), probe_name.as_deref())
            .map_err(|err| engine_error(EngineError::Output(err)))?;
        Ok::<_, AppError>((output.config(), output.metadata()))
    })
    .await
    .map_err(join_error)??;

    let (persist_id, persist_name) = if target_id.is_some() {
        (
            metadata.id.clone().or(target_id),
            Some(metadata.name.clone()).or(target_name),
        )
    } else {
        (None, None)
    };
    resonance_core::queries::save_audio_output_preference(
        persist_id,
        persist_name,
        db_state.inner(),
    )
    .await?;
    state.set_fallback_notice(None);
    Ok(AudioDevicePayload::from_parts(device_cfg, metadata, None))
}

/// Stop the engine, its reporter and its audio. `false` if none was running.
#[tauri::command]
pub fn audio_engine_shutdown(state: State<'_, AudioEngineState>) -> bool {
    state.set_fallback_notice(None);
    state.shutdown()
}

/// The track a `stream://` URL names.
///
/// The URL is the webview's credential-free handle; the track is what the
/// engine plays. The parse and the validation are the shell's — the engine
/// takes a track and never a URL.
fn track_for(url: &str) -> AppResult<TrackHandle> {
    crate::stream_protocol::parse_stream_target(url)
        .map_err(|error| AppError::System(error.message().to_string()))
}

/// Open a track and stop at its start, ready for [`audio_engine_play`].
///
/// `url` is the credential-free `stream://` URL: the credential is added here,
/// from `AuthState`, and never travels through the webview.
#[tauri::command]
pub async fn audio_engine_load(
    state: State<'_, AudioEngineState>,
    auth_state: State<'_, AuthState>,
    url: String,
    replay_gain: ReplayGainArgs,
) -> AppResult<AudioTrackPayload> {
    let engine = state.engine_or_err()?;
    let engine_meta = Arc::clone(&engine);
    let auth = auth_state.get()?;
    let gain = ReplayGainSettings::from(replay_gain);
    // The webview addresses a track with a `stream://` URL; the engine takes
    // the track itself. The URL's shape is this shell's business.
    let track = track_for(&url)?;
    let info = tauri::async_runtime::spawn_blocking(move || engine.load(auth, track, gain))
        .await
        .map_err(join_error)?
        .map_err(engine_error)?;
    Ok(AudioTrackPayload::from_track_and_engine(
        info,
        &engine_meta,
        state.fallback_notice(),
    ))
}

/// Start or resume playback.
#[tauri::command]
pub fn audio_engine_play(state: State<'_, AudioEngineState>) -> AppResult<()> {
    state.engine_or_err()?.play();
    Ok(())
}

/// Stop producing audio, keeping the position so `play` continues.
#[tauri::command]
pub fn audio_engine_pause(state: State<'_, AudioEngineState>) -> AppResult<()> {
    state.engine_or_err()?.pause();
    Ok(())
}

/// Jump to `seconds` from the start of the track.
#[tauri::command]
pub fn audio_engine_seek(state: State<'_, AudioEngineState>, seconds: f64) -> AppResult<()> {
    state.engine_or_err()?.seek(seconds);
    Ok(())
}

/// Stop the current track (the queue is kept; a load replaces it).
#[tauri::command]
pub fn audio_engine_stop(state: State<'_, AudioEngineState>) -> AppResult<()> {
    state.engine_or_err()?.stop();
    Ok(())
}

/// Set the output gain, `0.0..=1.0`.
///
/// An atomic store, not a command: the engine applies volume at the consumer, so
/// a dragged slider is heard immediately, and a round trip through the engine's
/// command channel would be latency the placement exists to avoid.
#[tauri::command]
pub fn audio_engine_set_volume(state: State<'_, AudioEngineState>, volume: f32) -> AppResult<()> {
    state.engine_or_err()?.set_volume(volume);
    Ok(())
}

/// Set all ten equaliser bands, in dB.
#[tauri::command]
pub fn audio_engine_set_eq_bands(
    state: State<'_, AudioEngineState>,
    gains_db: Vec<f32>,
) -> AppResult<()> {
    state.engine_or_err()?.set_eq_bands(&gains_db);
    Ok(())
}

/// Say what plays when the current track runs out, and how the two should join.
///
/// `transition` is `gapless`, `crossfade` or `hardCut`; `crossfadeSeconds` is
/// ignored unless it is a crossfade (and clamped by the engine either way). A hard
/// cut is refused by the engine with a reason — it is a *load* while something
/// plays, not a seam.
#[tauri::command]
pub async fn audio_engine_queue_next(
    state: State<'_, AudioEngineState>,
    auth_state: State<'_, AuthState>,
    url: String,
    replay_gain: ReplayGainArgs,
    transition: String,
    crossfade_seconds: f32,
) -> AppResult<AudioTrackPayload> {
    let engine = state.engine_or_err()?;
    let engine_meta = Arc::clone(&engine);
    let auth = auth_state.get()?;
    let gain = ReplayGainSettings::from(replay_gain);
    let transition = parse_transition(&transition)?;
    let track = track_for(&url)?;
    let info = tauri::async_runtime::spawn_blocking(move || {
        engine.queue_next(auth, track, gain, transition, crossfade_seconds)
    })
    .await
    .map_err(join_error)?
    .map_err(engine_error)?;
    Ok(AudioTrackPayload::from_track_and_engine(
        info,
        &engine_meta,
        state.fallback_notice(),
    ))
}

/// Forget a queued next track — the caller skipped, so there is a different next.
#[tauri::command]
pub fn audio_engine_clear_next(state: State<'_, AudioEngineState>) -> AppResult<()> {
    state.engine_or_err()?.clear_next();
    Ok(())
}

/// The engine's whole visible state, for a caller that prefers a poll to events.
#[tauri::command]
pub fn audio_engine_status(state: State<'_, AudioEngineState>) -> AppResult<AudioStatusPayload> {
    let engine = state.engine_or_err()?;
    Ok(status_payload(&engine))
}

/// Update the active and startup jitter buffer profile (`standard` or `high_stability`).
#[tauri::command]
pub fn set_audio_buffer_profile(
    state: State<'_, AudioEngineState>,
    profile: String,
) -> AppResult<Option<AudioStatusPayload>> {
    let parsed = BufferProfile::from_str(&profile).ok_or_else(|| {
        AppError::System(format!(
            "unknown buffer profile `{profile}`: expected standard or high_stability"
        ))
    })?;
    state.set_buffer_profile_pref(parsed);
    if let Some(engine) = state.engine() {
        engine.set_buffer_profile(parsed);
        Ok(Some(status_payload(&engine)))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;

    fn snapshot(
        state: EngineState,
        generation: u64,
        position_ms: u64,
        duration_ms: u64,
    ) -> Snapshot {
        Snapshot {
            state: Some(state),
            track_generation: generation,
            position_ms,
            duration_ms,
        }
    }

    // ---------------------------------------------------------------- transitions

    #[test]
    fn a_transition_name_is_parsed_or_refused() {
        assert_eq!(parse_transition("gapless").unwrap(), Transition::Gapless);
        assert_eq!(
            parse_transition("crossfade").unwrap(),
            Transition::Crossfade
        );
        assert_eq!(parse_transition("hardCut").unwrap(), Transition::HardCut);
        // The kebab-case spellings a frontend might send for the same thing.
        assert_eq!(parse_transition("hard-cut").unwrap(), Transition::HardCut);
        assert_eq!(parse_transition("hardcut").unwrap(), Transition::HardCut);
    }

    #[test]
    fn an_unknown_transition_is_an_error_not_a_default() {
        // Guessing would be the bug: a typo'd "crossfade" that silently became a
        // gapless seam is a wrong-sounding transition nobody can see.
        let err = parse_transition("fade").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("fade"), "{message}");
        assert!(message.contains("crossfade"), "{message}");
    }

    // --------------------------------------------------------------- replay gain

    #[test]
    fn replay_gain_args_default_to_nothing_at_all() {
        // `ReplayGainSettings::NONE` is the identity, and an empty payload must
        // land on it: a track with no tags plays unchanged.
        let settings = ReplayGainSettings::from(ReplayGainArgs::default());
        assert_eq!(settings.gain_db, 0.0);
        assert_eq!(settings.preamp_db, 0.0);
        assert_eq!(settings.peak, None);
        assert!(!settings.prevent_clip);
        assert_eq!(settings.linear_gain(), 1.0);
    }

    #[test]
    fn replay_gain_args_carry_every_field_through() {
        let settings = ReplayGainSettings::from(ReplayGainArgs {
            gain_db: -6.0206,
            preamp_db: 3.0,
            peak: Some(0.5),
            prevent_clip: true,
        });
        assert_eq!(settings.gain_db, -6.0206);
        assert_eq!(settings.preamp_db, 3.0);
        assert_eq!(settings.peak, Some(0.5));
        assert!(settings.prevent_clip);
        // −6.0206 dB + 3 dB is a gain below 1, so the 0.5 peak cannot constrain it.
        assert!(settings.linear_gain() < 1.0);
    }

    #[test]
    fn clip_prevention_is_the_engines_arithmetic_not_a_second_copy() {
        // +12 dB on a 0.5-peak track would clip; the ceiling is 1/0.5 = 2.0, which
        // is exactly +6.0206 dB — so prevention pulls the gain back to ≤ 2.0 and
        // `peak * gain <= 1.0` holds. This is the engine's own rule, reached
        // through the payload: a second implementation here would drift.
        let settings = ReplayGainSettings::from(ReplayGainArgs {
            gain_db: 12.0,
            preamp_db: 0.0,
            peak: Some(0.5),
            prevent_clip: true,
        });
        let gain = settings.linear_gain();
        assert!(
            gain <= 2.0 + f32::EPSILON,
            "gain {gain} exceeds the ceiling"
        );
        assert!(0.5 * gain <= 1.0 + f32::EPSILON);
    }

    // -------------------------------------------------------------------- errors

    #[test]
    fn the_engines_stage_survives_the_crossing() {
        use crate::audio::source::SourceError;
        let network = engine_error(EngineError::Source(SourceError::Transport(
            "HTTP 503".to_string(),
        )));
        assert!(matches!(network, AppError::Network(_)), "{network:?}");

        // A server that answered with its own error document is a fetch failure, not
        // a playback one: the frontend retries a fetch and holds the queue, and the
        // server's message survives into the toast (ticket 60).
        let refused = engine_error(EngineError::Source(SourceError::Server {
            status: 200,
            message: "no such file or directory".to_string(),
        }));
        assert!(matches!(refused, AppError::Network(_)), "{refused:?}");
        assert!(
            !matches!(refused, AppError::Playback(_)),
            "a missing file is not a format problem: {refused:?}"
        );
        assert!(
            refused.to_string().contains("no such file or directory"),
            "the server's words must reach the user: {refused}"
        );

        use crate::audio::mix::MixError;
        let playback = engine_error(EngineError::Mix(MixError::Unsupported { from: 6, to: 2 }));
        assert!(matches!(playback, AppError::Playback(_)), "{playback:?}");

        // The queue's own refusals are neither: they are a caller mistake.
        let refused = engine_error(EngineError::NotASeam);
        assert!(matches!(refused, AppError::System(_)), "{refused:?}");
        assert!(refused.to_string().contains("hard cut"));
    }

    #[test]
    fn a_stopped_engine_names_itself_instead_of_panicking() {
        let state = AudioEngineState::new();
        assert!(state.engine().is_none());
        let Err(err) = state.engine_or_err() else {
            panic!("no engine was ever started, so there is none to lend out");
        };
        assert!(err.to_string().contains("not running"), "{err}");
        assert!(!state.shutdown(), "nothing was running to stop");
    }

    // ------------------------------------------------------------- the reporter

    #[test]
    fn a_tick_that_changed_nothing_sends_nothing() {
        let now = snapshot(EngineState::Playing, 1, 1_000, 120_000);
        assert!(reports(&now, &now).is_empty());
    }

    #[test]
    fn a_moving_position_is_progress() {
        let prev = snapshot(EngineState::Playing, 1, 1_000, 120_000);
        let now = snapshot(EngineState::Playing, 1, 1_200, 120_000);
        assert_eq!(reports(&prev, &now), vec![Report::Progress]);
    }

    #[test]
    fn a_state_change_is_reported_and_so_is_the_progress_it_moves() {
        let prev = snapshot(EngineState::Ready, 1, 0, 120_000);
        let now = snapshot(EngineState::Playing, 1, 0, 120_000);
        // The state event carries the whole status, so a subscriber that missed
        // the load still learns what is playing.
        assert_eq!(reports(&prev, &now), vec![Report::State]);
    }

    #[test]
    fn a_track_change_is_the_generation_moving() {
        // A gapless seam and the end of a crossfade look identical from here: the
        // state stays `playing` and the generation moves. That is the design.
        let prev = snapshot(EngineState::Playing, 1, 119_000, 120_000);
        let now = snapshot(EngineState::Playing, 2, 0, 180_000);
        let events = reports(&prev, &now);
        assert!(events.contains(&Report::TrackChange), "{events:?}");
        assert!(events.contains(&Report::Progress), "{events:?}");
        // Not a state change: audio never stopped.
        assert!(!events.contains(&Report::State), "{events:?}");
    }

    #[test]
    fn ended_is_reported_once_and_only_when_it_arrives() {
        let playing = snapshot(EngineState::Playing, 1, 119_000, 120_000);
        let ended = snapshot(EngineState::Ended, 1, 120_000, 120_000);
        let events = reports(&playing, &ended);
        assert!(events.contains(&Report::Ended), "{events:?}");
        assert!(events.contains(&Report::State), "{events:?}");

        // The next tick is still `Ended`: the event must not fire again, or a
        // subscriber that advances the queue would advance it twice.
        let again = reports(&ended, &ended);
        assert!(!again.contains(&Report::Ended), "{again:?}");
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn a_track_with_no_declared_length_does_not_make_the_duration_a_change() {
        // An unknown length is the sentinel on both sides, so it never reads as a
        // change — otherwise every tick of a stream would emit progress.
        let prev = snapshot(EngineState::Playing, 1, 500, UNKNOWN_MS);
        let now = snapshot(EngineState::Playing, 1, 500, UNKNOWN_MS);
        assert!(reports(&prev, &now).is_empty());
    }

    #[test]
    fn the_first_tick_after_start_reports_the_status() {
        // Default is "nothing has been seen": the first look is a state change, so
        // a subscriber hears the engine's initial state without a separate poll —
        // and it is *only* that, because an unseen snapshot carries an unknown
        // length rather than a zero one.
        let first = snapshot(EngineState::Idle, 0, 0, UNKNOWN_MS);
        assert_eq!(reports(&Snapshot::default(), &first), vec![Report::State]);
    }

    // --------------------------------------------------- payloads and state naming

    #[test]
    fn every_engine_state_has_a_name() {
        for (state, name) in [
            (EngineState::Idle, "idle"),
            (EngineState::Loading, "loading"),
            (EngineState::Ready, "ready"),
            (EngineState::Playing, "playing"),
            (EngineState::Paused, "paused"),
            (EngineState::Ended, "ended"),
            (EngineState::Failed, "failed"),
        ] {
            assert_eq!(state_name(state), name);
        }
    }

    #[test]
    fn a_track_payload_reports_the_gain_the_engine_applied() {
        // The readout is the engine's number, not a TS recomputation: the ceiling
        // depends on the peak the server supplied.
        let payload: AudioTrackPayload = TrackInfo {
            sample_rate: 44_100,
            channels: 2,
            codec: "flac",
            bits_per_sample: Some(24),
            duration_seconds: Some(0.25),
            device: DeviceConfig {
                sample_rate: 48_000,
                channels: 2,
            },
            gain_db: -4.3,
            channel_transform: crate::audio::mix::ChannelTransform::Passthrough,
        }
        .into();
        assert_eq!(payload.sample_rate, 44_100);
        assert_eq!(payload.channels, 2);
        assert_eq!(payload.codec, "flac");
        assert_eq!(payload.bits_per_sample, Some(24));
        assert_eq!(payload.duration_seconds, Some(0.25));
        assert_eq!(payload.device.sample_rate, 48_000);
        assert_eq!(payload.gain_db, -4.3);
        assert_eq!(payload.channel_transform, None);
    }

    #[test]
    fn payloads_serialize_in_the_camel_case_shape_the_frontend_reads() {
        let status = AudioStatusPayload {
            state: "playing",
            position_seconds: 1.5,
            duration_seconds: None,
            track_generation: 3,
            underruns: 1,
            has_next: true,
            buffer_profile: "high_stability",
            buffer_target_ms: 1_500,
            ring_capacity_frames: 72_000,
            ring_available_frames: 36_000,
            ring_occupancy_pct: 50,
            stream_errors: 0,
        };
        let value = serde_json::to_value(status).unwrap();
        assert_eq!(value["state"], "playing");
        assert_eq!(value["positionSeconds"], 1.5);
        assert_eq!(value["durationSeconds"], serde_json::Value::Null);
        assert_eq!(value["trackGeneration"], 3);
        assert_eq!(value["underruns"], 1);
        assert_eq!(value["hasNext"], true);
        assert_eq!(value["bufferProfile"], "high_stability");
        assert_eq!(value["bufferTargetMs"], 1_500);
        assert_eq!(value["ringCapacityFrames"], 72_000);
        assert_eq!(value["ringAvailableFrames"], 36_000);
        assert_eq!(value["ringOccupancyPct"], 50);
        assert_eq!(value["streamErrors"], 0);
        // No snake_case leaks: a key the frontend cannot see is a field it cannot use.
        assert!(value.get("track_generation").is_none());
        assert!(value.get("buffer_profile").is_none());

        let args: ReplayGainArgs =
            serde_json::from_str(r#"{"gainDb":-6.0,"preampDb":1.0,"peak":0.5,"preventClip":true}"#)
                .unwrap();
        assert_eq!(args.gain_db, -6.0);
        assert_eq!(args.preamp_db, 1.0);
        assert_eq!(args.peak, Some(0.5));
        assert!(args.prevent_clip);
    }

    #[test]
    fn a_replay_gain_payload_missing_every_field_is_the_identity() {
        // `serde(default)` on each field is load-bearing: the frontend sends `{}`
        // for a track with no tags rather than guessing zeros itself.
        let args: ReplayGainArgs = serde_json::from_str("{}").unwrap();
        assert_eq!(ReplayGainSettings::from(args).linear_gain(), 1.0);
    }

    #[test]
    fn audio_device_payload_serializes_device_capabilities_and_wasapi_shared_flag() {
        use crate::audio::output::BufferSizeRange;
        let payload = AudioDevicePayload::from_parts(
            DeviceConfig {
                sample_rate: 96_000,
                channels: 2,
            },
            OutputDeviceMetadata {
                id: Some("wasapi:Speakers (USB DAC)".to_string()),
                name: "Speakers (USB DAC)".to_string(),
                host: "wasapi".to_string(),
                is_default: false,
                shared_mode: true,
                buffer_size: BufferSizeRange {
                    min_frames: Some(448),
                    max_frames: Some(4096),
                },
            },
            Some("Saved output device missing; fell back to system default.".to_string()),
        );
        let value = serde_json::to_value(payload).unwrap();
        assert_eq!(value["id"], "wasapi:Speakers (USB DAC)");
        assert_eq!(value["name"], "Speakers (USB DAC)");
        assert_eq!(value["host"], "wasapi");
        assert_eq!(value["isDefault"], false);
        assert_eq!(value["sharedMode"], true);
        assert_eq!(value["sampleRate"], 96_000);
        assert_eq!(value["channels"], 2);
        assert_eq!(value["minBufferFrames"], 448);
        assert_eq!(value["maxBufferFrames"], 4096);
        assert_eq!(
            value["fallbackNotice"],
            "Saved output device missing; fell back to system default."
        );
    }

    #[test]
    fn normalize_device_target_maps_blank_and_default_to_none() {
        assert_eq!(normalize_device_target(None), None);
        assert_eq!(normalize_device_target(Some("   ".to_string())), None);
        assert_eq!(normalize_device_target(Some("default".to_string())), None);
        assert_eq!(normalize_device_target(Some("DEFAULT".to_string())), None);
        assert_eq!(
            normalize_device_target(Some(" coreaudio:Built-in Output ".to_string())),
            Some("coreaudio:Built-in Output".to_string())
        );
    }

    #[test]
    fn audio_engine_state_tracks_and_clears_fallback_notice() {
        let state = AudioEngineState::new();
        assert_eq!(state.fallback_notice(), None);
        state.set_fallback_notice(Some("Fallback active".to_string()));
        assert_eq!(state.fallback_notice().as_deref(), Some("Fallback active"));
        assert!(!state.shutdown());
        state.set_fallback_notice(None);
        assert_eq!(state.fallback_notice(), None);
        assert_eq!(state.buffer_profile_pref(), BufferProfile::Standard);
        state.set_buffer_profile_pref(BufferProfile::HighStability);
        assert_eq!(state.buffer_profile_pref(), BufferProfile::HighStability);
    }
}
