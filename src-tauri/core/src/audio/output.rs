//! Output: samples into the device (ADR-0005).
//!
//! [`CpalOutput`] is the thin end of the engine: it asks for the device's own
//! configuration, builds a stream in whatever sample format that device wants,
//! and then pulls from a [`SampleProducer`] once per device buffer. Everything
//! that can be decided without a device — filling a buffer, the underrun rule,
//! the float-to-integer conversion — is a free function with no cpal type in its
//! signature, so it is unit-tested on a headless machine while the device call
//! itself stays one line wide.
//!
//! **The device is asked, not assumed.** A device reports its own sample rate and
//! channel count, and on the machines this ships to that is often *not* the
//! track's: a 44.1 kHz FLAC played on a 48 kHz-only device is the normal case,
//! not the corner. [`CpalOutput::config`] is therefore the first thing the engine
//! reads, because it is the number the resampler has to match (`super::resample`,
//! 19e) and the ring buffer has to be sized in. Sample format is negotiated the
//! same way: ALSA's default through PipeWire is frequently `S16_LE`, while AAudio
//! and most desktop defaults are `F32`, so all ten cpal sample formats are
//! accepted instead of only the convenient one.
//!
//! **Underrun renders silence.** [`render`] fills whatever the producer could not
//! supply with zeros and *reports* how much was real, so a starved buffer is a
//! short gap rather than a repeated buffer, and the caller can see it happening.
//! A real-time callback must never block, wait for a lock or allocate in the
//! steady state; see [`RingProducer`], which is the consumer side of the ring
//! buffer in [`super::source`] and the reason that ring has a `try_read`.
//!
//! **Measured here, because the number sizes the ring.** On this development
//! machine (PipeWire behind ALSA's `default`, 44.1 kHz, stereo) the device asks
//! for **2162 frames per callback on average — about 49 ms** at the default
//! buffer size. Two consequences the engine inherits: the ring must hold at least
//! a couple of those periods or the first callbacks underrun, and a pause, a seek
//! or a track change is *at best* one period away from being audible, so ~49 ms
//! is the floor on transport latency until a smaller period is requested and
//! measured (ticket 51). Neither [ring capacity](super::source::RingBuffer::new)
//! nor the period is guessed at here: [`AudioOutput::config`] is the rate, and
//! the buffer report is what a latency budget gets built from.
//!
//! **Not `Send`, on purpose.** cpal's streams must be created and dropped on the
//! same thread on some backends (ALSA in particular), so [`CpalOutput`] is
//! single-threaded by construction and the controller owns it on the thread that
//! drives playback. The producer, by contrast, is `Send` because it moves into
//! the device's callback thread — which is why the ring is shared by `Arc`.
//!
//! **On Android**, cpal's AAudio backend needs the process's `JVM`/context to be
//! initialised before a stream is built (Tauri's Android glue does this at
//! startup) and, when the app links `c++_shared`, cpal's `oboe-shared-stdcxx`
//! feature. Neither is exercised by a test here — it is device work for 19f.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, StreamConfig, SupportedBufferSize};
use serde::{Deserialize, Serialize};

use super::source::RingBuffer;

/// What the device will accept.
///
/// Read from the device, never guessed: [`AudioOutput::config`] is what the
/// resampler must produce and what the ring must hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceConfig {
    /// Frames per second the device runs at.
    pub sample_rate: u32,
    /// Interleaved channels the device expects.
    pub channels: usize,
}

impl fmt::Display for DeviceConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} Hz, {} ch", self.sample_rate, self.channels)
    }
}

/// Hardware buffer bounds reported by the backend, in frames per callback.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BufferSizeRange {
    pub min_frames: Option<u32>,
    pub max_frames: Option<u32>,
}

/// Identity and capabilities of an audio output device, independent of cpal types.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioOutputDeviceInfo {
    /// Deterministic device identifier: `<host>:<normalized_name>` for the first
    /// occurrence on `<host>`, or `<host>:<normalized_name>#<n>` (`n >= 2`) when
    /// duplicate names exist (e.g. identical USB DACs or ALSA virtual nodes).
    pub id: String,
    pub name: String,
    pub host: String,
    pub is_default: bool,
    /// True on Windows WASAPI where cpal opens streams in shared mode through the
    /// Windows audio mixer rather than exclusive bit-perfect mode.
    pub shared_mode: bool,
    pub sample_rate: u32,
    pub channels: usize,
    pub min_buffer_frames: Option<u32>,
    pub max_buffer_frames: Option<u32>,
}

/// Metadata attached to a running [`AudioOutput`] instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputDeviceMetadata {
    pub id: Option<String>,
    pub name: String,
    pub host: String,
    pub is_default: bool,
    pub shared_mode: bool,
    pub buffer_size: BufferSizeRange,
}

impl Default for OutputDeviceMetadata {
    fn default() -> Self {
        Self {
            id: None,
            name: "Audio output".to_string(),
            host: "native".to_string(),
            is_default: true,
            shared_mode: false,
            buffer_size: BufferSizeRange::default(),
        }
    }
}

/// Why the output stage failed.
///
/// Like [`super::decode::DecodeError`] and [`super::source::SourceError`], this
/// is deliberately not the app's `AppError`: the engine acts on these four cases
/// differently, and none of them is a user-facing string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputError {
    /// The host has no output device at all — a headless machine, or an audio
    /// server that is not running. Recoverable by the user, so it is its own
    /// case rather than a backend string.
    NoDevice,
    /// The device exists but reports no default output configuration.
    NoConfig(String),
    /// The device will not take any sample format this build can write.
    UnsupportedFormat(SampleFormat),
    /// The backend refused to build, start or stop a stream.
    Backend(String),
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OutputError::NoDevice => write!(f, "no audio output device is available"),
            OutputError::NoConfig(reason) => {
                write!(f, "the audio device declares no output format: {reason}")
            }
            OutputError::UnsupportedFormat(format) => {
                write!(
                    f,
                    "the audio device wants an unsupported sample format: {format:?}"
                )
            }
            OutputError::Backend(reason) => write!(f, "audio output failed: {reason}"),
        }
    }
}

impl std::error::Error for OutputError {}

impl From<cpal::DefaultStreamConfigError> for OutputError {
    fn from(err: cpal::DefaultStreamConfigError) -> Self {
        match err {
            cpal::DefaultStreamConfigError::DeviceNotAvailable => OutputError::NoDevice,
            other => OutputError::NoConfig(other.to_string()),
        }
    }
}

impl From<cpal::BuildStreamError> for OutputError {
    fn from(err: cpal::BuildStreamError) -> Self {
        match err {
            cpal::BuildStreamError::DeviceNotAvailable => OutputError::NoDevice,
            other => OutputError::Backend(other.to_string()),
        }
    }
}

impl From<cpal::PlayStreamError> for OutputError {
    fn from(err: cpal::PlayStreamError) -> Self {
        OutputError::Backend(err.to_string())
    }
}

impl From<cpal::PauseStreamError> for OutputError {
    fn from(err: cpal::PauseStreamError) -> Self {
        OutputError::Backend(err.to_string())
    }
}

/// Anything that can hand the device interleaved `f32` samples.
///
/// `Send` because implementations move into the device's own callback thread.
/// Implementations must not block: returning fewer samples than asked for is the
/// supported way to say "not enough right now", and [`render`] turns the rest
/// into silence.
pub trait SampleProducer: Send {
    /// Fill `out` with interleaved samples, returning how many were written.
    ///
    /// A return value less than `out.len()` means an underrun: the caller must
    /// treat the remainder as silence. Implementations must not return more than
    /// `out.len()`.
    fn fill(&mut self, out: &mut [f32]) -> usize;
}

/// Fill `out` from `producer`, silencing whatever it could not supply.
///
/// Returns the number of samples that were real audio rather than silence, which
/// is the underrun measure the engine reports. A producer that overreports (a bug
/// in a future implementation) is clamped rather than trusted.
pub fn render(producer: &mut dyn SampleProducer, out: &mut [f32]) -> usize {
    let written = producer.fill(out).min(out.len());
    out[written..].fill(0.0);
    written
}

/// The consumer side of [`RingBuffer`], as the device's callback sees it.
///
/// The ring is shared with the decode thread, so this holds an `Arc`. `try_read`
/// is what makes the callback real-time-safe: if the decode thread holds the lock
/// the callback would have to wait for, the ring says `None` and this renders
/// silence rather than blocking a thread that must return before the next period.
pub struct RingProducer {
    ring: Arc<RingBuffer>,
}

impl RingProducer {
    /// Wrap a shared ring.
    pub fn new(ring: Arc<RingBuffer>) -> Self {
        Self { ring }
    }
}

impl SampleProducer for RingProducer {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        self.ring.try_read(out).unwrap_or(0)
    }
}

/// An open output stream.
///
/// A trait so the engine can be driven in a test without a device (19f); the
/// shipping implementation is [`CpalOutput`].
pub trait AudioOutput {
    /// The device's own rate and channel count.
    fn config(&self) -> DeviceConfig;

    /// Device identity, host, shared-mode flag, and buffer bounds.
    fn metadata(&self) -> OutputDeviceMetadata {
        OutputDeviceMetadata::default()
    }

    /// Start pulling from `producer`, which runs on the device's callback thread
    /// from here on. Starting an already-playing output replaces the producer.
    fn play(&mut self, producer: Box<dyn SampleProducer>) -> Result<(), OutputError>;

    /// Stop calling the producer without giving up the device.
    fn pause(&mut self) -> Result<(), OutputError>;

    /// Resume after [`AudioOutput::pause`].
    fn resume(&mut self) -> Result<(), OutputError>;

    /// How many times the backend has reported a stream error.
    ///
    /// Counted rather than logged, because the report arrives on the audio
    /// thread; the engine surfaces it so a device that is glitching says so
    /// instead of producing an unexplained click.
    fn error_count(&self) -> u64;
}

/// Normalize an OS audio device name by collapsing whitespace runs and trimming.
pub fn normalize_device_name(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        "Unknown audio device".to_string()
    } else {
        collapsed
    }
}

/// Canonical lowercase host slug derived from `cpal::HostId` without
/// OS-conditional enum arms (e.g. `"alsa"`, `"wasapi"`, `"coreaudio"`).
pub fn host_slug_from_id(host_id: cpal::HostId) -> String {
    match format!("{host_id:?}").as_str() {
        "Alsa" => "alsa".to_string(),
        "Jack" => "jack".to_string(),
        "Wasapi" => "wasapi".to_string(),
        "Asio" => "asio".to_string(),
        "CoreAudio" => "coreaudio".to_string(),
        "AAudio" => "aaudio".to_string(),
        "Oboe" => "oboe".to_string(),
        other => other.to_ascii_lowercase(),
    }
}

/// Windows WASAPI streams built through `cpal::Device::build_output_stream`
/// run in shared mode through the Windows audio mixer.
pub fn is_shared_mode_host(host_slug: &str) -> bool {
    host_slug == "wasapi"
}

/// Deterministic device-ID derivation for `cpal 0.15.3` (which exposes only
/// `Device::name()` and no OS-stable `Device::id()`):
///
/// 1. Normalize the raw device name with [`normalize_device_name`].
/// 2. Format `<host_slug>:<normalized_name>` for the first occurrence of that
///    name on the host.
/// 3. For any duplicate (`n >= 2`) with the same normalized name on that host
///    (common with ALSA virtual/hardware PCMs or identical USB DACs), append
///    `#<n>` -> `<host_slug>:<normalized_name>#<n>`.
pub fn derive_device_ids(host_slug: &str, normalized_names: &[String]) -> Vec<String> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let mut ids = Vec::with_capacity(normalized_names.len());
    for name in normalized_names {
        let count = counts.entry(name.as_str()).or_insert(0);
        *count += 1;
        if *count == 1 {
            ids.push(format!("{host_slug}:{name}"));
        } else {
            ids.push(format!("{host_slug}:{name}#{count}"));
        }
    }
    ids
}

/// Strip the `<host>:` prefix and optional `#<digits>` disambiguation suffix
/// from a derived device ID so name-based secondary matching can recover when
/// a device shifts port or duplicate index.
pub fn extract_name_from_device_id(id: &str) -> String {
    let without_host = match id.split_once(':') {
        Some((prefix, rest))
            if !prefix.is_empty()
                && !prefix.contains(char::is_whitespace)
                && prefix.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') =>
        {
            rest
        }
        _ => id,
    };
    let without_suffix = match without_host.rsplit_once('#') {
        Some((base, suffix))
            if !base.is_empty()
                && !suffix.is_empty()
                && suffix.chars().all(|c| c.is_ascii_digit()) =>
        {
            base
        }
        _ => without_host,
    };
    normalize_device_name(without_suffix)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MatchResolution {
    Default,
    ExactId,
    NameSecondary,
    FallbackToDefault { requested_label: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedCandidate {
    pub index: usize,
    pub resolution: MatchResolution,
}

/// Resolve a saved `(preferred_id, preferred_name)` against enumerated devices:
/// 1. `None`, `""`, or `"default"` -> host default device.
/// 2. Primary match -> exact `device.id == preferred_id`.
/// 3. Secondary match -> case-insensitive normalized name match (preferring
///    default if multiple devices share that name).
/// 4. Fallback -> host default device with `FallbackToDefault`.
pub(crate) fn resolve_candidate_index(
    devices: &[AudioOutputDeviceInfo],
    preferred_id: Option<&str>,
    preferred_name: Option<&str>,
) -> Option<ResolvedCandidate> {
    if devices.is_empty() {
        return None;
    }
    let default_idx = devices.iter().position(|d| d.is_default).unwrap_or(0);
    let trimmed_id = preferred_id.map(str::trim).filter(|s| !s.is_empty());
    let Some(target_id) = trimmed_id else {
        return Some(ResolvedCandidate {
            index: default_idx,
            resolution: MatchResolution::Default,
        });
    };
    if target_id.eq_ignore_ascii_case("default") {
        return Some(ResolvedCandidate {
            index: default_idx,
            resolution: MatchResolution::Default,
        });
    }

    if let Some(exact) = devices.iter().position(|d| d.id == target_id) {
        return Some(ResolvedCandidate {
            index: exact,
            resolution: MatchResolution::ExactId,
        });
    }

    let lookup_name = preferred_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_device_name)
        .unwrap_or_else(|| extract_name_from_device_id(target_id));

    if let Some(by_name) = devices
        .iter()
        .position(|d| d.is_default && d.name.eq_ignore_ascii_case(&lookup_name))
        .or_else(|| {
            devices
                .iter()
                .position(|d| d.name.eq_ignore_ascii_case(&lookup_name))
        })
    {
        return Some(ResolvedCandidate {
            index: by_name,
            resolution: MatchResolution::NameSecondary,
        });
    }

    let requested_label = preferred_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_device_name)
        .unwrap_or_else(|| extract_name_from_device_id(target_id));
    Some(ResolvedCandidate {
        index: default_idx,
        resolution: MatchResolution::FallbackToDefault { requested_label },
    })
}

fn buffer_range_from_supported(buffer_size: &SupportedBufferSize) -> BufferSizeRange {
    match buffer_size {
        SupportedBufferSize::Range { min, max } => BufferSizeRange {
            min_frames: Some(*min),
            max_frames: Some(*max),
        },
        SupportedBufferSize::Unknown => BufferSizeRange::default(),
    }
}

fn probe_buffer_range(
    device: &cpal::Device,
    default_cfg: &cpal::SupportedStreamConfig,
) -> BufferSizeRange {
    // CoreAudio aggregate/Bluetooth devices can report Unknown on default_output_config
    // or fail supported_output_configs(); merge matching range bounds defensively.
    let mut range = buffer_range_from_supported(default_cfg.buffer_size());
    let Ok(configs) = device.supported_output_configs() else {
        return range;
    };
    let target_rate = default_cfg.sample_rate();
    let target_channels = default_cfg.channels();
    for cfg in configs {
        if cfg.channels() != target_channels
            || target_rate < cfg.min_sample_rate()
            || target_rate > cfg.max_sample_rate()
        {
            continue;
        }
        if let SupportedBufferSize::Range { min, max } = cfg.buffer_size() {
            range.min_frames = Some(match range.min_frames {
                Some(prev) => prev.min(*min),
                None => *min,
            });
            range.max_frames = Some(match range.max_frames {
                Some(prev) => prev.max(*max),
                None => *max,
            });
        }
    }
    range
}

struct EnumeratedDevice {
    device: cpal::Device,
    info: AudioOutputDeviceInfo,
    sample_format: SampleFormat,
}

fn enumerate_host_devices() -> Result<Vec<EnumeratedDevice>, OutputError> {
    let host = cpal::default_host();
    let host_slug = host_slug_from_id(host.id());
    let shared_mode = is_shared_mode_host(&host_slug);
    let default_device = host.default_output_device();
    let default_name = default_device
        .as_ref()
        .and_then(|d| d.name().ok())
        .map(|n| normalize_device_name(&n));

    let mut raw_entries: Vec<(cpal::Device, String, cpal::SupportedStreamConfig)> = Vec::new();
    if let Ok(devices) = host.output_devices() {
        for device in devices {
            // ALSA enumerates virtual/busy PCMs whose name or config probe can fail;
            // skip unusable nodes rather than failing the whole list.
            let Ok(supported) = device.default_output_config() else {
                continue;
            };
            let raw_name = device
                .name()
                .unwrap_or_else(|_| "Unknown audio device".to_string());
            let name = normalize_device_name(&raw_name);
            raw_entries.push((device, name, supported));
        }
    }

    // Some ALSA / headless setups expose `default_output_device()` even when it
    // was omitted or filtered from `output_devices()`. Keep it reachable.
    let default_present = default_name
        .as_ref()
        .is_some_and(|dn| raw_entries.iter().any(|(_, n, _)| n == dn));
    if !default_present {
        if let Some(def) = default_device {
            if let Ok(supported) = def.default_output_config() {
                let name = def
                    .name()
                    .map(|n| normalize_device_name(&n))
                    .unwrap_or_else(|_| "Default Output".to_string());
                raw_entries.insert(0, (def, name, supported));
            }
        }
    }

    let names: Vec<String> = raw_entries.iter().map(|(_, n, _)| n.clone()).collect();
    let ids = derive_device_ids(&host_slug, &names);

    let mut default_assigned = false;
    let mut out = Vec::with_capacity(raw_entries.len());
    for ((device, name, supported), id) in raw_entries.into_iter().zip(ids.into_iter()) {
        let is_default = if !default_assigned
            && default_name.as_ref().is_some_and(|dn| dn == &name)
        {
            default_assigned = true;
            true
        } else {
            false
        };
        let buffer_range = probe_buffer_range(&device, &supported);
        let info = AudioOutputDeviceInfo {
            id,
            name,
            host: host_slug.clone(),
            is_default,
            shared_mode,
            sample_rate: supported.sample_rate().0,
            channels: supported.channels() as usize,
            min_buffer_frames: buffer_range.min_frames,
            max_buffer_frames: buffer_range.max_frames,
        };
        out.push(EnumeratedDevice {
            device,
            info,
            sample_format: supported.sample_format(),
        });
    }

    if !default_assigned {
        if let Some(first) = out.first_mut() {
            first.info.is_default = true;
        }
    }

    Ok(out)
}

/// Enumerate available host audio output devices with capabilities.
pub fn list_output_devices() -> Result<Vec<AudioOutputDeviceInfo>, OutputError> {
    let devices = enumerate_host_devices()?;
    Ok(devices.into_iter().map(|d| d.info).collect())
}

/// A [`AudioOutput`] backed by cpal: ALSA/PipeWire on Linux, AAudio on Android,
/// WASAPI (shared mode) on Windows, CoreAudio on macOS.
pub struct CpalOutput {
    device: cpal::Device,
    sample_format: SampleFormat,
    config: DeviceConfig,
    metadata: OutputDeviceMetadata,
    stream: Option<cpal::Stream>,
    /// Errors reported by the device's callback. Counted rather than logged:
    /// this runs on the audio thread, and a player that quietly drops a device
    /// error is a player with an unexplained click.
    errors: Arc<AtomicU64>,
}

impl CpalOutput {
    fn from_enumerated(entry: EnumeratedDevice) -> Self {
        let config = DeviceConfig {
            sample_rate: entry.info.sample_rate,
            channels: entry.info.channels,
        };
        let metadata = OutputDeviceMetadata {
            id: Some(entry.info.id),
            name: entry.info.name,
            host: entry.info.host,
            is_default: entry.info.is_default,
            shared_mode: entry.info.shared_mode,
            buffer_size: BufferSizeRange {
                min_frames: entry.info.min_buffer_frames,
                max_frames: entry.info.max_buffer_frames,
            },
        };
        Self {
            device: entry.device,
            sample_format: entry.sample_format,
            config,
            metadata,
            stream: None,
            errors: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Open the default output device and read its configuration.
    ///
    /// Nothing is streamed until [`AudioOutput::play`], which is what lets the
    /// engine size its ring and its resampler against the real device rate first.
    pub fn open() -> Result<Self, OutputError> {
        let (output, _) = Self::open_with_preference(None, None)?;
        Ok(output)
    }

    /// Open a saved device by `(preferred_id, preferred_name)`, trying exact ID
    /// first, then name-based secondary matching, then falling back to the
    /// default device and returning a human-readable notice for the UI.
    pub fn open_with_preference(
        preferred_id: Option<&str>,
        preferred_name: Option<&str>,
    ) -> Result<(Self, Option<String>), OutputError> {
        let mut entries = enumerate_host_devices()?;
        let infos: Vec<AudioOutputDeviceInfo> = entries.iter().map(|e| e.info.clone()).collect();
        let Some(resolved) = resolve_candidate_index(&infos, preferred_id, preferred_name) else {
            return Err(OutputError::NoDevice);
        };
        let notice = match &resolved.resolution {
            MatchResolution::FallbackToDefault { requested_label } => Some(format!(
                "Saved output device \"{requested_label}\" is unavailable; fell back to system default."
            )),
            _ => None,
        };
        let chosen = entries.swap_remove(resolved.index);
        Ok((Self::from_enumerated(chosen), notice))
    }

    /// Open an explicit target device (for user-triggered switches). Returns an
    /// error instead of silently falling back if a specific non-default device
    /// cannot be matched or opened, enabling safe rollback to the previous output.
    pub fn open_target(
        target_id: Option<&str>,
        target_name: Option<&str>,
    ) -> Result<Self, OutputError> {
        let mut entries = enumerate_host_devices()?;
        let infos: Vec<AudioOutputDeviceInfo> = entries.iter().map(|e| e.info.clone()).collect();
        let Some(resolved) = resolve_candidate_index(&infos, target_id, target_name) else {
            return Err(OutputError::NoDevice);
        };
        if let MatchResolution::FallbackToDefault { requested_label } = resolved.resolution {
            return Err(OutputError::NoConfig(format!(
                "selected output device \"{requested_label}\" is no longer connected"
            )));
        }
        let chosen = entries.swap_remove(resolved.index);
        Ok(Self::from_enumerated(chosen))
    }

    /// Open a device description as a [`cpal::Stream`] of the device's own type.
    ///
    /// The sample format is dispatched here rather than converted after the fact:
    /// cpal builds a typed stream, so the conversion to the device's type happens
    /// inside the callback, in one pass over the buffer, with no intermediate
    /// allocation on the steady-state path.
    fn build(
        device: &cpal::Device,
        sample_format: SampleFormat,
        config: &StreamConfig,
        producer: Box<dyn SampleProducer>,
        errors: Arc<AtomicU64>,
    ) -> Result<cpal::Stream, OutputError> {
        macro_rules! build_typed {
            ($($format:ident => $sample:ty),+ $(,)?) => {
                match sample_format {
                    $(SampleFormat::$format => {
                        build_stream::<$sample>(device, config, producer, errors)
                    })+
                    other => Err(OutputError::UnsupportedFormat(other)),
                }
            };
        }

        build_typed!(
            I8 => i8, I16 => i16, I32 => i32, I64 => i64,
            U8 => u8, U16 => u16, U32 => u32, U64 => u64,
            F32 => f32, F64 => f64,
        )
    }
}

impl AudioOutput for CpalOutput {
    fn config(&self) -> DeviceConfig {
        self.config
    }

    fn metadata(&self) -> OutputDeviceMetadata {
        self.metadata.clone()
    }

    fn play(&mut self, producer: Box<dyn SampleProducer>) -> Result<(), OutputError> {
        let cpal_config = StreamConfig {
            channels: self.config.channels as u16,
            sample_rate: cpal::SampleRate(self.config.sample_rate),
            // The device's own buffer size. Asking for a specific one is a
            // latency/dropout trade that wants a measurement on real hardware,
            // so it is not guessed at here.
            buffer_size: cpal::BufferSize::Default,
        };

        let stream = Self::build(
            &self.device,
            self.sample_format,
            &cpal_config,
            producer,
            Arc::clone(&self.errors),
        )?;
        stream.play()?;

        // Replacing the stream drops the previous one, which stops it.
        self.stream = Some(stream);
        Ok(())
    }

    fn pause(&mut self) -> Result<(), OutputError> {
        match &self.stream {
            Some(stream) => Ok(stream.pause()?),
            None => Ok(()),
        }
    }

    fn resume(&mut self) -> Result<(), OutputError> {
        match &self.stream {
            Some(stream) => Ok(stream.play()?),
            None => Ok(()),
        }
    }

    fn error_count(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }
}

/// Build a stream that pulls `f32` from `producer` and hands it to the device in
/// its own sample type.
///
/// The `f32` view of the callback's buffer is allocated once and reused — the
/// first callback pays for it, the steady state does not — because allocating in
/// an audio callback is how a player produces periodic clicks under load.
fn build_stream<T>(
    device: &cpal::Device,
    config: &StreamConfig,
    mut producer: Box<dyn SampleProducer>,
    errors: Arc<AtomicU64>,
) -> Result<cpal::Stream, OutputError>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let mut scratch: Vec<f32> = Vec::new();

    device
        .build_output_stream(
            config,
            move |out: &mut [T], _info| {
                if scratch.len() < out.len() {
                    scratch.resize(out.len(), 0.0);
                }
                let view = &mut scratch[..out.len()];
                render(producer.as_mut(), view);
                convert(view, out);
            },
            move |_err| {
                errors.fetch_add(1, Ordering::Relaxed);
            },
            None,
        )
        .map_err(OutputError::from)
}

/// Convert `f32` samples into the device's sample type.
///
/// Rust's float-to-integer casts saturate, so a sample above full scale **clips**
/// instead of wrapping into the opposite sign — which matters because the EQ and
/// ReplayGain upstream can both push a sample past ±1.0, and a wrap would turn a
/// loud passage into a full-scale click. Pinned by a test.
fn convert<T: cpal::Sample + FromSample<f32>>(samples: &[f32], out: &mut [T]) {
    for (dst, src) in out.iter_mut().zip(samples) {
        *dst = T::from_sample(*src);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    /// A producer that hands out a fixed slice once, then nothing.
    struct OneShot {
        samples: Vec<f32>,
        written: usize,
    }

    impl OneShot {
        fn new(samples: Vec<f32>) -> Self {
            Self {
                samples,
                written: 0,
            }
        }
    }

    impl SampleProducer for OneShot {
        fn fill(&mut self, out: &mut [f32]) -> usize {
            let remaining = &self.samples[self.written..];
            let take = remaining.len().min(out.len());
            out[..take].copy_from_slice(&remaining[..take]);
            self.written += take;
            take
        }
    }

    /// A producer that claims to have written more than the buffer holds.
    struct Overreporting;

    impl SampleProducer for Overreporting {
        fn fill(&mut self, out: &mut [f32]) -> usize {
            out.iter_mut().for_each(|sample| *sample = 0.25);
            out.len() + 1_000
        }
    }

    // -----------------------------------------------------------------------
    // The underrun rule
    // -----------------------------------------------------------------------

    #[test]
    fn render_writes_the_producers_samples_then_silence() {
        let mut producer = OneShot::new(vec![0.5, -0.5, 1.0]);
        // Poisoned with a value that must not survive: an underrun is silence,
        // not the previous buffer played again.
        let mut out = [9.9f32; 8];

        assert_eq!(render(&mut producer, &mut out), 3);
        assert_eq!(&out[..3], &[0.5, -0.5, 1.0]);
        assert!(out[3..].iter().all(|sample| *sample == 0.0), "{out:?}");
    }

    #[test]
    fn render_reports_a_full_buffer_as_entirely_real_audio() {
        let mut producer = OneShot::new(vec![1.0, 2.0, 3.0, 4.0]);
        let mut out = [0.0f32; 4];
        assert_eq!(render(&mut producer, &mut out), 4);
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
    }

    #[test]
    fn render_silences_an_empty_producer_and_calls_it_an_underrun() {
        let mut producer = OneShot::new(Vec::new());
        let mut out = [9.9f32; 4];
        assert_eq!(render(&mut producer, &mut out), 0);
        assert_eq!(out, [0.0; 4]);
    }

    #[test]
    fn render_clamps_a_producer_that_overreports_rather_than_trusting_it() {
        // A future producer returning a bad count must not panic or let the
        // caller index past the buffer.
        let mut producer = Overreporting;
        let mut out = [0.0f32; 4];
        assert_eq!(render(&mut producer, &mut out), 4);
        assert_eq!(out, [0.25; 4]);
    }

    // -----------------------------------------------------------------------
    // The ring, as the callback sees it
    // -----------------------------------------------------------------------

    #[test]
    fn a_ring_producer_delivers_samples_in_order() {
        let ring = Arc::new(RingBuffer::new(16));
        ring.write(&[1.0, 2.0, 3.0]);

        let mut producer = RingProducer::new(Arc::clone(&ring));
        let mut out = [0.0f32; 8];
        assert_eq!(render(&mut producer, &mut out), 3);
        assert_eq!(&out[..3], &[1.0, 2.0, 3.0]);
        assert_eq!(&out[3..], &[0.0; 5]);

        // Once the ring is drained the callback gets silence, not stale samples.
        let mut again = [9.9f32; 4];
        assert_eq!(render(&mut producer, &mut again), 0);
        assert_eq!(again, [0.0; 4]);
    }

    #[test]
    fn a_producer_thread_feeds_the_callback_without_loss_or_reordering() {
        // The real shape: one thread decodes into the ring, the callback drains
        // it. Nothing may be lost, duplicated or reordered, and a starved
        // callback must produce silence rather than wait.
        const TOTAL: usize = 10_000;
        let ring = Arc::new(RingBuffer::new(128));

        let writer = {
            let ring = Arc::clone(&ring);
            std::thread::spawn(move || {
                let mut written = 0usize;
                while written < TOTAL {
                    let chunk: Vec<f32> = (written..(written + 32).min(TOTAL))
                        .map(|i| i as f32)
                        .collect();
                    let pushed = ring.write(&chunk);
                    written += pushed;
                    if pushed == 0 {
                        std::thread::yield_now();
                    }
                }
            })
        };

        let mut producer = RingProducer::new(Arc::clone(&ring));
        let mut received = Vec::with_capacity(TOTAL);
        let mut out = [0.0f32; 64];
        while received.len() < TOTAL {
            let real = render(&mut producer, &mut out);
            received.extend_from_slice(&out[..real]);
            // The rest of `out` was silence; a real callback plays it and asks
            // again next period, which is exactly what this loop models.
            if real == 0 {
                std::thread::yield_now();
            }
        }
        writer.join().unwrap();

        let expected: Vec<f32> = (0..TOTAL).map(|i| i as f32).collect();
        assert_eq!(received, expected);
    }

    // -----------------------------------------------------------------------
    // The conversion at the device boundary
    // -----------------------------------------------------------------------

    #[test]
    fn converting_to_a_narrower_type_clips_instead_of_wrapping() {
        // The property that keeps an EQ boost or a ReplayGain tag from turning a
        // loud passage into a full-scale click. dasp's own docs call these
        // conversions lossy above full scale; Rust's saturating casts are what
        // make them lossy in the safe direction.
        let samples = [0.0, 1.0, -1.0, 1.5, -1.5, 4.0];
        let mut out = [0i16; 6];
        convert(&samples, &mut out);
        assert_eq!(out, [0, i16::MAX, i16::MIN, i16::MAX, i16::MIN, i16::MAX]);
    }

    #[test]
    fn converting_covers_the_signed_unsigned_and_float_paths() {
        let samples = [0.0f32, 1.0, -1.0];

        let mut unsigned = [0u16; 3];
        convert(&samples, &mut unsigned);
        assert_eq!(unsigned[0], 32_768, "unsigned zero is mid-scale");
        assert!(unsigned[1] > unsigned[0] && unsigned[2] < unsigned[0]);

        let mut small = [0i8; 3];
        convert(&samples, &mut small);
        assert_eq!(small, [0, i8::MAX, i8::MIN]);

        // A device that takes f32 (the common case) must be bit-exact: no
        // conversion at all, no clipping of values inside the range.
        let mut floats = [0.0f32; 3];
        convert(&[0.125, -0.375, 0.5], &mut floats);
        assert_eq!(floats, [0.125, -0.375, 0.5]);
    }

    // -----------------------------------------------------------------------
    // Errors
    // -----------------------------------------------------------------------

    #[test]
    fn a_missing_device_is_its_own_error_not_a_backend_string() {
        // "No audio device" is recoverable by the user (start the audio server,
        // plug in headphones) and must be distinguishable from a device that
        // exists but refused the request.
        assert_eq!(
            OutputError::from(cpal::DefaultStreamConfigError::DeviceNotAvailable),
            OutputError::NoDevice
        );
        assert_eq!(
            OutputError::from(cpal::BuildStreamError::DeviceNotAvailable),
            OutputError::NoDevice
        );

        let backend = OutputError::from(cpal::BuildStreamError::InvalidArgument);
        assert!(
            matches!(backend, OutputError::Backend(_)),
            "a real backend failure must stay a backend failure: {backend:?}"
        );
    }

    #[test]
    fn every_error_has_a_sentence_for_the_user() {
        let cases = [
            OutputError::NoDevice,
            OutputError::NoConfig("no formats".to_string()),
            OutputError::UnsupportedFormat(SampleFormat::I64),
            OutputError::Backend("device busy".to_string()),
        ];
        for error in cases {
            let message = error.to_string();
            assert!(!message.is_empty(), "{error:?} has no message");
            assert!(
                !message.contains("Error {"),
                "{error:?} leaked a Debug dump into the user-facing text"
            );
        }

        let unsupported = OutputError::UnsupportedFormat(SampleFormat::I64).to_string();
        assert!(
            unsupported.contains("I64"),
            "the message must name the format it cannot handle: {unsupported}"
        );
    }

    #[test]
    fn a_device_config_reads_as_rate_and_channels() {
        let config = DeviceConfig {
            sample_rate: 48_000,
            channels: 2,
        };
        assert_eq!(config.to_string(), "48000 Hz, 2 ch");
    }

    // -----------------------------------------------------------------------
    // Device ID derivation & name-based secondary matching
    // -----------------------------------------------------------------------

    #[test]
    fn device_ids_disambiguate_duplicates_deterministically() {
        let names = vec![
            normalize_device_name("  Built-in   Audio "),
            normalize_device_name("USB Audio DAC"),
            normalize_device_name("USB Audio DAC"),
            normalize_device_name("USB Audio DAC"),
        ];
        let ids = derive_device_ids("alsa", &names);
        assert_eq!(
            ids,
            vec![
                "alsa:Built-in Audio",
                "alsa:USB Audio DAC",
                "alsa:USB Audio DAC#2",
                "alsa:USB Audio DAC#3",
            ]
        );
    }

    #[test]
    fn resolver_uses_exact_id_then_name_secondary_match_then_default_fallback() {
        let devices = vec![
            AudioOutputDeviceInfo {
                id: "wasapi:Speakers (Realtek)".to_string(),
                name: "Speakers (Realtek)".to_string(),
                host: "wasapi".to_string(),
                is_default: true,
                shared_mode: true,
                sample_rate: 48_000,
                channels: 2,
                min_buffer_frames: Some(480),
                max_buffer_frames: Some(4800),
            },
            AudioOutputDeviceInfo {
                id: "wasapi:Schiit Modi 3E#2".to_string(),
                name: "Schiit Modi 3E".to_string(),
                host: "wasapi".to_string(),
                is_default: false,
                shared_mode: true,
                sample_rate: 96_000,
                channels: 2,
                min_buffer_frames: Some(256),
                max_buffer_frames: Some(4096),
            },
        ];

        // Exact ID match.
        let exact = resolve_candidate_index(&devices, Some("wasapi:Schiit Modi 3E#2"), None)
            .expect("candidate");
        assert_eq!(exact.index, 1);
        assert_eq!(exact.resolution, MatchResolution::ExactId);

        // Index shifted (`#1` -> `#2`): secondary name match recovers the DAC.
        let secondary = resolve_candidate_index(
            &devices,
            Some("wasapi:Schiit Modi 3E"),
            Some("Schiit Modi 3E"),
        )
        .expect("candidate");
        assert_eq!(secondary.index, 1);
        assert_eq!(secondary.resolution, MatchResolution::NameSecondary);

        // Missing device falls back to default and reports requested label.
        let fallback = resolve_candidate_index(
            &devices,
            Some("coreaudio:Missing DAC"),
            Some("Missing DAC"),
        )
        .expect("candidate");
        assert_eq!(fallback.index, 0);
        assert_eq!(
            fallback.resolution,
            MatchResolution::FallbackToDefault {
                requested_label: "Missing DAC".to_string()
            }
        );
    }

    // -----------------------------------------------------------------------
    // The device itself. Ignored by default because a test run on a machine with
    // no sound card would fail for a reason that is not a code defect.
    // -----------------------------------------------------------------------

    #[test]
    #[ignore = "needs a working output device; run with --ignored to hear the fixture"]
    fn a_tone_plays_through_the_real_device() {
        use crate::audio::decode::TrackDecoder;
        use std::sync::atomic::{AtomicU64, AtomicUsize};

        /// Counts how often the callback ran and how much it asked for, so that
        /// "it played" and "how big a buffer this device uses" are both measured
        /// rather than assumed. Both counters are plain atomics: no lock, no
        /// allocation, nothing that would change the timing being measured.
        struct Counting {
            inner: RingProducer,
            calls: Arc<AtomicUsize>,
            samples: Arc<AtomicU64>,
        }

        impl SampleProducer for Counting {
            fn fill(&mut self, out: &mut [f32]) -> usize {
                self.calls.fetch_add(1, Ordering::Relaxed);
                self.samples.fetch_add(out.len() as u64, Ordering::Relaxed);
                self.inner.fill(out)
            }
        }

        let mut output: Box<dyn AudioOutput> = Box::new(CpalOutput::open().expect("a device"));
        let config = output.config();
        eprintln!("device: {config}");

        let path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio/tone.wav");
        let mut decoder = TrackDecoder::open_file(&path).expect("the fixture");
        let channels = config.channels.max(1);
        let mut mono = vec![0.0f32; 4096];
        let ring = Arc::new(RingBuffer::new(48_000 * channels));

        // Duplicate each mono sample across the device's channels. (The tone's
        // rate is 44.1 kHz and the device's may not be — 19e's resampler is what
        // makes that exact, so this probe is allowed to be a little sharp on a
        // 48 kHz device.)
        let mut queued = 0usize;
        loop {
            let frames = decoder.decode_into(&mut mono).unwrap();
            if frames == 0 {
                break;
            }
            let mut interleaved = Vec::with_capacity(frames * channels);
            for frame in &mono[..frames] {
                for _ in 0..channels {
                    interleaved.push(*frame);
                }
            }
            queued += ring.write(&interleaved);
        }
        eprintln!("queued {queued} samples");

        let calls = Arc::new(AtomicUsize::new(0));
        let samples = Arc::new(AtomicU64::new(0));
        output
            .play(Box::new(Counting {
                inner: RingProducer::new(Arc::clone(&ring)),
                calls: Arc::clone(&calls),
                samples: Arc::clone(&samples),
            }))
            .expect("the stream must start");

        std::thread::sleep(std::time::Duration::from_millis(400));
        output.pause().expect("the stream must stop");

        let calls = calls.load(Ordering::Relaxed);
        let samples = samples.load(Ordering::Relaxed);
        let buffer_frames = samples / calls.max(1) as u64 / channels as u64;
        let buffer_ms = buffer_frames as f64 * 1000.0 / f64::from(config.sample_rate);
        eprintln!(
            "callback ran {calls} times, asking for {samples} samples \
             → {buffer_frames} frames/buffer ≈ {buffer_ms:.1} ms"
        );

        assert!(calls > 0, "the device never asked for samples");
        assert!(
            buffer_frames > 0 && buffer_ms < 1_000.0,
            "a device buffer of {buffer_ms} ms is not a plausible period"
        );
        assert_eq!(output.error_count(), 0, "the backend reported an error");
    }
}
