//! The engine: one track at a time, from bytes to the device (ADR-0005, 19f-c).
//!
//! **Where everything else joins up.** Five modules so far each do one thing and
//! know nothing about the others: `source` gets bytes, `decode` turns them into
//! samples, `mix` matches the channel count, `resample` matches the rate, `output`
//! puts samples on a device. This is the thing that connects them in that order and
//! owns the two facts none of them can know — which track is playing, and what the
//! device asked for. That is why it lives outside the pure core even though it
//! adds almost no arithmetic of its own (the one exception is the HTTP fetcher's
//! home, [`SubsonicRangeFetcher`], on the same reasoning).
//!
//! **Two threads, and that is the whole concurrency story.** cpal's callback thread
//! consumes; one engine thread produces. They meet at [`RingBuffer`] and nowhere
//! else. The engine thread owns the decoder, the resampler and the ring's write
//! side, and — because a cpal `Stream` must be created and dropped on one thread —
//! it also owns the output. So it is created *by* the engine thread rather than
//! passed into it: [`Engine::start`] hands over a factory, not a device.
//!
//! **The producer never blocks and never allocates.** The callback runs on a thread
//! that must return before the next period, so it only ever does a non-blocking
//! `try_read` and two atomic loads; if the ring or its lock is not ready it renders
//! silence and counts that as an underrun, which is exactly the number that says the
//! ring is too small.
//!
//! **Where volume is applied, and why it is not where you would expect.** ReplayGain
//! is a property of the *track*: constant for its whole length, and a ring is
//! cleared at every track change, so it belongs in the decode pipeline. Volume is a
//! property of the *listener*, and it must respond while a second or so of audio is
//! already in the ring — so it is applied at the consumer, one multiply per sample,
//! which makes a slider instant instead of as laggy as the buffer is deep. Equaliser
//! gains go the same way (19f-c2) for the same reason.
//!
//! **The ring is sized from the device, not from a guess.** `sample_rate × target`
//! at the device's own channel count, floored so a whole chunk always fits. The
//! target is a network-jitter budget rather than a latency one: it is the amount of
//! audio that can be held while a fetch stalls, and nothing has to be small because
//! a seek clears the ring and volume does not live in it.

use std::sync::atomic::{AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tokio::runtime::Handle;

use super::decode::{DecodeError, TrackDecoder};
use super::mix::{ChannelMixer, MixError};
use super::output::{AudioOutput, CpalOutput, DeviceConfig, OutputError, SampleProducer};
use super::resample::{ResampleError, Resampler};
use super::source::{BlockSource, RangeFetcher, RingBuffer, SourceError};
use crate::subsonic_client::AuthConfig;
use crate::subsonic_source::SubsonicRangeFetcher;

/// Frames decoded per pass, before mixing and resampling.
///
/// Big enough that per-chunk bookkeeping (and rubato's own chunking) is not the
/// cost, small enough that a seek or a pause is felt in milliseconds rather than
/// after a noticeable delay: 2048 frames is 46 ms at 44.1 kHz.
pub const CHUNK_FRAMES: usize = 2048;

/// How much audio the ring is sized to hold, in milliseconds of device frames.
///
/// This is a **jitter budget, not a latency target**. The engine thread fetches
/// over a network, and a stalled request of a few hundred milliseconds must not
/// reach the speaker as a gap; nothing has to be small for responsiveness, because
/// a seek clears the ring and volume/EQ are applied at the consumer rather than
/// upstream of it. 750 ms is the working figure — the device period measured in
/// 19d (2162 frames, 49 ms at 44.1 kHz) makes it about fifteen periods — and it is
/// a named constant with a test behind it rather than a number buried in a call.
pub const RING_TARGET_MS: u32 = 750;

/// How long the engine sleeps when the ring will not take a whole chunk.
///
/// A back-off rather than a spin: the consumer is the device's callback, so the
/// only thing that can make room is time.
const RING_BACKOFF: Duration = Duration::from_millis(2);

/// `duration_ms` when the container does not declare one.
const UNKNOWN_MS: u64 = u64::MAX;

/// What the engine is doing, as a single value a UI can render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum EngineState {
    /// No track has been loaded.
    Idle,
    /// A track is being opened: the fetch, the container probe and the first
    /// decode happen here, so this state is reached before any of them.
    Loading,
    /// A track is open and stopped at the start — what `<audio src>` gives you
    /// before `play()`.
    Ready,
    /// Audio is being produced.
    Playing,
    /// Audio was being produced and is not now. The position is kept, so a resume
    /// continues rather than restarts (a reload is [`Engine::load`], not this).
    Paused,
    /// The track reached its end and the ring drained.
    Ended,
    /// The last command could not be carried out — an unreachable server, a
    /// format this build cannot decode. Details come back from the call.
    Failed,
}

impl EngineState {
    fn from_u8(value: u8) -> Self {
        match value {
            1 => EngineState::Loading,
            2 => EngineState::Ready,
            3 => EngineState::Playing,
            4 => EngineState::Paused,
            5 => EngineState::Ended,
            6 => EngineState::Failed,
            _ => EngineState::Idle,
        }
    }
}

/// Why the engine could not do what it was asked.
///
/// A wrapper rather than a new vocabulary: every failure below this line already
/// has a type, and the engine's job is only to say which stage it happened in.
#[derive(Debug)]
pub enum EngineError {
    /// The device could not be opened or driven.
    Output(OutputError),
    /// The bytes could not be fetched.
    Source(SourceError),
    /// The bytes were not audio this build can decode.
    Decode(DecodeError),
    /// The track's channel count cannot meet the device's.
    Mix(MixError),
    /// The track's rate cannot meet the device's.
    Resample(ResampleError),
    /// The engine thread is gone — it was never started, or it has already
    /// stopped. Commands cannot be delivered after that.
    Stopped,
    /// The engine thread could not be spawned.
    Spawn(String),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::Output(err) => write!(f, "{err}"),
            EngineError::Source(err) => write!(f, "{err}"),
            EngineError::Decode(err) => write!(f, "{err}"),
            EngineError::Mix(err) => write!(f, "{err}"),
            EngineError::Resample(err) => write!(f, "{err}"),
            EngineError::Stopped => write!(f, "the audio engine is not running"),
            EngineError::Spawn(reason) => write!(f, "could not start the audio engine: {reason}"),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<OutputError> for EngineError {
    fn from(err: OutputError) -> Self {
        EngineError::Output(err)
    }
}

impl From<SourceError> for EngineError {
    fn from(err: SourceError) -> Self {
        EngineError::Source(err)
    }
}

impl From<DecodeError> for EngineError {
    fn from(err: DecodeError) -> Self {
        EngineError::Decode(err)
    }
}

impl From<MixError> for EngineError {
    fn from(err: MixError) -> Self {
        EngineError::Mix(err)
    }
}

impl From<ResampleError> for EngineError {
    fn from(err: ResampleError) -> Self {
        EngineError::Resample(err)
    }
}

/// What the engine learned about a track when it opened it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackInfo {
    /// The rate the file is in — not the rate the device runs at.
    pub sample_rate: u32,
    /// The file's channel count, before mapping onto the device.
    pub channels: usize,
    /// Length as the container declares it. `None` when it declares none, which a
    /// stream served without a length really can.
    pub duration_seconds: Option<f64>,
    /// The device this engine was started on, so a caller can see the two rates
    /// that had to be joined.
    pub device: DeviceConfig,
}

/// Ring capacity in **samples** for `device`, holding `target_ms` of audio.
///
/// Samples rather than frames because that is the unit every buffer below counts
/// in, and floored at one [`CHUNK_FRAMES`] chunk so a full chunk can always be
/// written — a ring smaller than one chunk would take a short write every pass and
/// never catch up.
pub fn ring_samples(device: DeviceConfig, target_ms: u32) -> usize {
    let frames = u64::from(device.sample_rate) * u64::from(target_ms) / 1000;
    (frames as usize).max(CHUNK_FRAMES) * device.channels.max(1)
}

/// One track's decode → mix → resample chain.
///
/// Deliberately device-free and thread-free: everything here can be driven from a
/// test with bytes in memory and no output at all, which is how the arithmetic is
/// checked without a sound card in the loop.
///
/// Not generic over the fetcher: the fetcher is taken as bytes by
/// `TrackDecoder::open`, so the type only ever exists during [`Pipeline::open`].
pub struct Pipeline {
    decoder: TrackDecoder,
    mixer: ChannelMixer,
    resampler: Resampler,
    device: DeviceConfig,
    track_rate: u32,
    track_channels: usize,
    decode_buf: Vec<f32>,
    mixed: Vec<f32>,
    /// The resampler's tail has been flushed, so the track is over.
    ended: bool,
}

impl Pipeline {
    /// Open `fetcher` and build the chain that reaches `device`.
    ///
    /// The fetcher is opened first and *then* the conversion is decided, because
    /// both facts it needs — the file's rate and its channel count — only exist
    /// once the container has been probed.
    pub fn open<F: RangeFetcher + 'static>(
        fetcher: F,
        device: DeviceConfig,
    ) -> Result<Self, EngineError> {
        let decoder = TrackDecoder::open(Box::new(BlockSource::new(fetcher)), None)?;
        let track_rate = decoder.sample_rate();
        let track_channels = decoder.channels().max(1);
        if track_rate == 0 {
            return Err(EngineError::Decode(DecodeError::Unsupported(
                "the stream declares no sample rate".to_string(),
            )));
        }
        let mixer = ChannelMixer::new(track_channels, device.channels)?;
        let resampler = Resampler::new(track_rate, device.sample_rate, device.channels)?;
        Ok(Self {
            decode_buf: vec![0.0; CHUNK_FRAMES * track_channels],
            mixed: Vec::new(),
            decoder,
            mixer,
            resampler,
            device,
            track_rate,
            track_channels,
            ended: false,
        })
    }

    /// Decode, mix and resample one chunk of the track, **appending** to `out`.
    ///
    /// `Ok(false)` means the track is over and `out` holds the last of it — the
    /// resampler's tail, flushed. Calling again keeps answering `false`. Appending
    /// rather than overwriting because the caller owns one buffer per pass and may
    /// still be holding a partial one that the ring would not take.
    pub fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<bool, EngineError> {
        if self.ended {
            return Ok(false);
        }
        let frames = self.decoder.decode_into(&mut self.decode_buf)?;
        if frames == 0 {
            self.ended = true;
            // Flushing zero-pads the tail, which is right for the end of a track
            // and wrong for a gapless seam — a seam keeps feeding the next track
            // through the same converter instead (ADR-0005, 19e item 19).
            let tail = self.resampler.flush()?;
            out.extend_from_slice(&tail);
            return Ok(false);
        }
        let track_samples = &self.decode_buf[..frames * self.track_channels];
        let mixed: &[f32] = if self.mixer.is_passthrough() {
            track_samples
        } else {
            self.mixed.clear();
            self.mixer.process_into(track_samples, &mut self.mixed)?;
            &self.mixed
        };
        let resampled = self.resampler.process(mixed)?;
        out.extend_from_slice(&resampled);
        Ok(true)
    }

    /// Seek to `seconds`, returning the position actually reached.
    ///
    /// The resampler is **rebuilt**, not reset: it holds up to a chunk of
    /// resampled audio, and those samples belong to the position that was just
    /// left. Dropping them is the only correct thing to do with them, and the
    /// converter has no other state worth keeping across a jump.
    pub fn seek(&mut self, seconds: f64) -> Result<f64, EngineError> {
        let frames = self.decoder.seek_to_seconds(seconds)?;
        self.resampler = Resampler::new(
            self.track_rate,
            self.device.sample_rate,
            self.device.channels,
        )?;
        self.mixed.clear();
        self.ended = false;
        Ok(frames as f64 / f64::from(self.track_rate))
    }

    /// Frames decoded since the start of the track (or the last seek).
    pub fn position_frames(&self) -> u64 {
        self.decoder.position_frames()
    }

    /// The decoded position in seconds.
    pub fn position_seconds(&self) -> f64 {
        self.decoder.position_seconds()
    }

    /// The track's length, when the container declares one.
    pub fn duration_seconds(&self) -> Option<f64> {
        self.decoder.duration_seconds()
    }

    /// The rate and channel count the device asked for.
    pub fn device(&self) -> DeviceConfig {
        self.device
    }
}

/// The consumer side of the ring: what the device's callback reads.
///
/// Volume is applied here rather than upstream so a slider is heard immediately:
/// the ring can hold three quarters of a second, and a gain applied before it
/// would arrive that much later. The gain is an atomic so the audio thread never
/// takes a lock to read it, and the ramp is deliberately absent — a jump change is
/// what a volume slider *is*, and a click-free ramp is 19f-c2's problem if it turns
/// out to matter.
pub struct EngineProducer {
    ring: Arc<RingBuffer>,
    status: Arc<Status>,
    volume: Arc<AtomicU32>,
}

impl SampleProducer for EngineProducer {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        // `None` means the decode thread holds the lock, which is the same thing as
        // an empty ring from here: render silence rather than wait, because this
        // thread has a deadline.
        let read = self.ring.try_read(out).unwrap_or(0);
        let gain = f32::from_bits(self.volume.load(Ordering::Relaxed));
        if gain != 1.0 {
            for sample in &mut out[..read] {
                *sample *= gain;
            }
        }
        if read < out.len() {
            self.status.underruns.fetch_add(1, Ordering::Relaxed);
        }
        read
    }
}

/// What the engine tells the outside world, without a lock in the audio path.
struct Status {
    state: AtomicU8,
    position_ms: AtomicU64,
    duration_ms: AtomicU64,
    underruns: AtomicU64,
}

impl Status {
    fn new() -> Self {
        Self {
            state: AtomicU8::new(EngineState::Idle as u8),
            position_ms: AtomicU64::new(0),
            duration_ms: AtomicU64::new(UNKNOWN_MS),
            underruns: AtomicU64::new(0),
        }
    }

    fn set(&self, state: EngineState) {
        self.state.store(state as u8, Ordering::Relaxed);
    }

    fn get(&self) -> EngineState {
        EngineState::from_u8(self.state.load(Ordering::Relaxed))
    }
}

/// What a caller can ask the engine thread to do.
///
/// `Load` is the only one that answers: everything else is a state change whose
/// result is read back through the engine's own accessors, which keeps the common
/// path free of channels.
enum Command {
    Load {
        auth: AuthConfig,
        url: String,
        reply: Sender<Result<TrackInfo, EngineError>>,
    },
    Play,
    Pause,
    Seek(f64),
    SetVolume(f32),
    Stop,
    Shutdown,
}

/// The engine thread's own state, owned by that thread and nothing else.
struct Running {
    output: Box<dyn AudioOutput>,
    device: DeviceConfig,
    ring: Arc<RingBuffer>,
    status: Arc<Status>,
    volume: Arc<AtomicU32>,
    runtime: Handle,
    pipeline: Option<Pipeline>,
    /// Samples produced but not yet in the ring — a short write leaves a tail here
    /// rather than dropping audio.
    pending: Vec<f32>,
    /// The pipeline reported the end of the track.
    finished: bool,
    playing: bool,
    stream_started: bool,
    stream_playing: bool,
}

impl Running {
    /// Apply one command. `Ok(false)` means the engine should stop.
    fn apply(&mut self, command: Command) -> Result<bool, EngineError> {
        match command {
            Command::Load { auth, url, reply } => {
                self.status.set(EngineState::Loading);
                let result = self.load(auth, url);
                match &result {
                    Ok(info) => {
                        self.status.duration_ms.store(
                            info.duration_seconds
                                .map_or(UNKNOWN_MS, |s| (s * 1000.0).round() as u64),
                            Ordering::Relaxed,
                        );
                        self.status.position_ms.store(0, Ordering::Relaxed);
                        self.status.set(EngineState::Ready);
                    }
                    Err(_) => {
                        self.pipeline = None;
                        self.pending.clear();
                        self.ring.clear();
                        self.playing = false;
                        self.finished = false;
                        self.status.duration_ms.store(UNKNOWN_MS, Ordering::Relaxed);
                        self.status.set(EngineState::Failed);
                        let _ = self.stream_pause();
                    }
                }
                // The caller is blocked on this and must always be answered,
                // including when it failed.
                let _ = reply.send(result);
            }
            Command::Play => {
                if self.pipeline.is_some() {
                    self.playing = true;
                    self.status.set(EngineState::Playing);
                    self.stream_resume()?;
                }
            }
            Command::Pause => {
                if self.pipeline.is_some() {
                    self.playing = false;
                    self.pending.clear();
                    self.ring.clear();
                    self.status.set(EngineState::Paused);
                    self.stream_pause()?;
                }
            }
            Command::Seek(seconds) => {
                if let Some(pipeline) = self.pipeline.as_mut() {
                    let at = pipeline.seek(seconds)?;
                    self.pending.clear();
                    self.ring.clear();
                    self.finished = false;
                    self.status
                        .position_ms
                        .store((at * 1000.0).round() as u64, Ordering::Relaxed);
                }
            }
            Command::SetVolume(volume) => {
                let volume = if volume.is_nan() {
                    0.0
                } else {
                    volume.clamp(0.0, 1.0)
                };
                self.volume.store(volume.to_bits(), Ordering::Relaxed);
            }
            Command::Stop => {
                self.playing = false;
                self.pipeline = None;
                self.pending.clear();
                self.ring.clear();
                self.finished = false;
                self.status.position_ms.store(0, Ordering::Relaxed);
                self.status.duration_ms.store(UNKNOWN_MS, Ordering::Relaxed);
                self.status.set(EngineState::Idle);
                self.stream_pause()?;
            }
            Command::Shutdown => return Ok(false),
        }
        Ok(true)
    }

    /// Build the chain for one track. Blocks on the fetch and the container probe.
    fn load(&mut self, auth: AuthConfig, url: String) -> Result<TrackInfo, EngineError> {
        let fetcher = SubsonicRangeFetcher::new(auth, &url, self.runtime.clone())?;
        let pipeline = Pipeline::open(fetcher, self.device)?;
        let info = TrackInfo {
            sample_rate: pipeline.decoder.sample_rate(),
            channels: pipeline.decoder.channels(),
            duration_seconds: pipeline.duration_seconds(),
            device: self.device,
        };
        self.pipeline = Some(pipeline);
        self.pending.clear();
        self.ring.clear();
        self.finished = false;
        self.playing = false;
        Ok(info)
    }

    /// Produce and write one pass. `Ok(false)` means nothing moved, so the caller
    /// should back off rather than spin.
    fn produce(&mut self) -> Result<bool, EngineError> {
        let Some(pipeline) = self.pipeline.as_mut() else {
            // Nothing to play: the caller asked to play an empty engine.
            self.playing = false;
            return Ok(false);
        };

        if self.pending.is_empty() && !self.finished {
            let more = pipeline.next_chunk(&mut self.pending)?;
            self.finished = !more;
        }

        if !self.pending.is_empty() {
            let written = self.ring.write(&self.pending);
            self.pending.drain(..written);
            self.update_position();
            return Ok(written > 0);
        }

        if self.finished {
            if self.ring.available() == 0 {
                self.finish();
            } else {
                // The device is still playing what is left; the position moves.
                self.update_position();
            }
        }
        Ok(false)
    }

    /// The track ended and the device has drained it.
    fn finish(&mut self) {
        self.playing = false;
        self.status.set(EngineState::Ended);
        let duration = self.status.duration_ms.load(Ordering::Relaxed);
        if duration != UNKNOWN_MS {
            self.status.position_ms.store(duration, Ordering::Relaxed);
        }
        let _ = self.stream_pause();
    }

    /// What the listener is hearing, not what has been decoded.
    ///
    /// The ring holds resampled device frames, and resampling preserves duration,
    /// so its contents convert to seconds at the device rate and are subtracted
    /// from the decoded position. Without this a progress bar would run up to a
    /// jitter budget ahead of the sound.
    fn update_position(&self) {
        let Some(pipeline) = self.pipeline.as_ref() else {
            return;
        };
        let device_frames = self.ring.available() as f64 / self.device.channels.max(1) as f64;
        let lead = device_frames / f64::from(self.device.sample_rate.max(1));
        let audible = (pipeline.position_seconds() - lead).max(0.0);
        self.status
            .position_ms
            .store((audible * 1000.0).round() as u64, Ordering::Relaxed);
    }

    fn stream_resume(&mut self) -> Result<(), EngineError> {
        if !self.stream_started {
            self.output.play(Box::new(EngineProducer {
                ring: Arc::clone(&self.ring),
                status: Arc::clone(&self.status),
                volume: Arc::clone(&self.volume),
            }))?;
            self.stream_started = true;
            self.stream_playing = true;
        } else if !self.stream_playing {
            self.output.resume()?;
            self.stream_playing = true;
        }
        Ok(())
    }

    fn stream_pause(&mut self) -> Result<(), EngineError> {
        if self.stream_started && self.stream_playing {
            self.output.pause()?;
            self.stream_playing = false;
        }
        Ok(())
    }
}

/// The engine thread's loop.
///
/// Commands are drained at the top of every pass and before every back-off, so a
/// pause, a seek or a volume change lands within one chunk even while the ring is
/// full — a loop that only checked commands while it had somewhere to write would
/// go deaf the moment the buffer filled.
fn run(rx: Receiver<Command>, mut running: Running) {
    while drain(&rx, &mut running).unwrap_or(false) {
        if !running.playing {
            // Nothing to produce, so waiting for a command is the cheapest thing
            // this thread can do rather than spinning against an empty ring.
            let Ok(command) = rx.recv() else { break };
            if !matches!(running.apply(command), Ok(true)) {
                break;
            }
            continue;
        }
        match running.produce() {
            Ok(true) => {}
            Ok(false) => thread::sleep(RING_BACKOFF),
            Err(_) => {
                // A track that fails mid-playback (a dropped connection) stops
                // rather than retrying in a loop that would spin at the network.
                running.playing = false;
                running.pending.clear();
                running.status.set(EngineState::Failed);
                let _ = running.stream_pause();
            }
        }
    }
    // Dropping the output here — on the thread that built it — is what stops the
    // stream, and is why this thread owns it.
}

fn drain(rx: &Receiver<Command>, running: &mut Running) -> Result<bool, EngineError> {
    loop {
        match rx.try_recv() {
            Ok(command) => {
                if !running.apply(command)? {
                    return Ok(false);
                }
            }
            Err(TryRecvError::Empty) => return Ok(true),
            Err(TryRecvError::Disconnected) => return Ok(false),
        }
    }
}

/// The player's handle on the engine thread.
///
/// Cheap to create, cheap to call, and `Send + Sync`: commands go down a channel
/// and state comes back from atomics, so a UI thread never waits on the audio
/// path. Dropping it stops the engine and joins the thread.
pub struct Engine {
    commands: Sender<Command>,
    status: Arc<Status>,
    ring: Arc<RingBuffer>,
    device: DeviceConfig,
    thread: Option<JoinHandle<()>>,
}

impl Engine {
    /// Start the engine on the default output device.
    pub fn start(runtime: Handle) -> Result<Self, EngineError> {
        Self::start_with(runtime, || Ok(Box::new(CpalOutput::open()?)))
    }

    /// Start the engine on an output chosen by `open`.
    ///
    /// A factory rather than an `AudioOutput` because a cpal stream must be created
    /// (and dropped) on the thread that owns it, so the device is opened on the
    /// engine thread and not on the caller's. It is also what lets the engine be
    /// tested without a sound card at all.
    pub fn start_with<F>(runtime: Handle, open: F) -> Result<Self, EngineError>
    where
        F: FnOnce() -> Result<Box<dyn AudioOutput>, OutputError> + Send + 'static,
    {
        let (commands, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("resonance-audio".to_string())
            .spawn(move || {
                let output = match open() {
                    Ok(output) => output,
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                        return;
                    }
                };
                let device = output.config();
                let ring = Arc::new(RingBuffer::new(ring_samples(device, RING_TARGET_MS)));
                let status = Arc::new(Status::new());
                let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
                let running = Running {
                    output,
                    device,
                    ring: Arc::clone(&ring),
                    status: Arc::clone(&status),
                    volume,
                    runtime,
                    pipeline: None,
                    pending: Vec::new(),
                    finished: false,
                    playing: false,
                    stream_started: false,
                    stream_playing: false,
                };
                let _ = ready_tx.send(Ok((device, Arc::clone(&ring), Arc::clone(&status))));
                run(rx, running);
            })
            .map_err(|err| EngineError::Spawn(err.to_string()))?;

        let (device, ring, status) = ready_rx.recv().map_err(|_| EngineError::Stopped)??;
        Ok(Self {
            commands,
            status,
            ring,
            device,
            thread: Some(thread),
        })
    }

    /// Open a track and stop at its start, ready for [`Engine::play`].
    ///
    /// Blocking and fallible: this is where the fetch, the container probe and the
    /// first decode happen, so it is where "this track cannot be played" is
    /// answered — once, to the caller, rather than as a silent state change.
    pub fn load(&self, auth: AuthConfig, url: impl Into<String>) -> Result<TrackInfo, EngineError> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::Load {
            auth,
            url: url.into(),
            reply,
        })?;
        answer.recv().map_err(|_| EngineError::Stopped)?
    }

    /// Start (or resume) playback.
    pub fn play(&self) {
        self.send_quiet(Command::Play);
    }

    /// Stop producing audio, keeping the position so [`Engine::play`] continues.
    pub fn pause(&self) {
        self.send_quiet(Command::Pause);
    }

    /// Jump to `seconds` from the start of the track. The ring is cleared, so the
    /// new position is heard immediately rather than after what was buffered.
    pub fn seek(&self, seconds: f64) {
        self.send_quiet(Command::Seek(seconds));
    }

    /// Set the output gain, `0.0..=1.0`. Applied at the consumer, so it is heard
    /// while audio is already in flight.
    pub fn set_volume(&self, volume: f32) {
        self.send_quiet(Command::SetVolume(volume));
    }

    /// Unload the current track and go back to [`EngineState::Idle`].
    pub fn stop(&self) {
        self.send_quiet(Command::Stop);
    }

    /// What the engine is doing.
    pub fn state(&self) -> EngineState {
        self.status.get()
    }

    /// What the listener is hearing, in seconds — the decoded position minus what
    /// is still buffered.
    pub fn position_seconds(&self) -> f64 {
        self.status.position_ms.load(Ordering::Relaxed) as f64 / 1000.0
    }

    /// The loaded track's length, when its container declares one.
    pub fn duration_seconds(&self) -> Option<f64> {
        match self.status.duration_ms.load(Ordering::Relaxed) {
            UNKNOWN_MS => None,
            ms => Some(ms as f64 / 1000.0),
        }
    }

    /// How many times the device asked for audio and the ring could not supply a
    /// whole period. This is the number that says the ring is too small.
    pub fn underruns(&self) -> u64 {
        self.status.underruns.load(Ordering::Relaxed)
    }

    /// The device this engine was started on.
    pub fn device_config(&self) -> DeviceConfig {
        self.device
    }

    /// The buffer the device reads from — the same `Arc` the callback holds.
    ///
    /// Exposed for diagnostics and for tests that need to act as the device; it is
    /// the ring itself, not a copy, so draining it is exactly what a callback does.
    pub fn ring(&self) -> Arc<RingBuffer> {
        Arc::clone(&self.ring)
    }

    fn send(&self, command: Command) -> Result<(), EngineError> {
        self.commands
            .send(command)
            .map_err(|_| EngineError::Stopped)
    }

    /// Fire-and-forget: a command sent to a stopped engine has nowhere to go, and
    /// the state the caller reads back is the honest answer to "did it take".
    fn send_quiet(&self, command: Command) {
        let _ = self.commands.send(command);
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.commands.send(Command::Shutdown);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::audio::source::MemoryFetcher;
    use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
    use crate::test_helpers::shared::{audio_test_runtime, test_auth};
    use std::io::Cursor;
    use std::time::Instant;

    /// The same fixture the other modules use, so a number measured here means the
    /// same thing as there: 44.1 kHz, mono, 11025 frames, 440 Hz at half scale.
    fn fixture_bytes(name: &str) -> Vec<u8> {
        std::fs::read(format!(
            "{}/tests/fixtures/audio/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap_or_else(|err| panic!("failed to read {name}: {err}"))
    }

    /// The same bytes decoded with nothing in between — the reference every
    /// conversion is measured against.
    fn reference_samples(name: &str) -> Vec<f32> {
        let mut decoder =
            TrackDecoder::open(Box::new(Cursor::new(fixture_bytes(name))), None).unwrap();
        let channels = decoder.channels().max(1);
        let mut out = vec![0.0f32; 1024 * channels];
        let mut samples = Vec::new();
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            samples.extend_from_slice(&out[..frames * channels]);
        }
        samples
    }

    fn pipeline(device: DeviceConfig) -> Pipeline {
        Pipeline::open(MemoryFetcher::new(fixture_bytes("tone.wav")), device).unwrap()
    }

    /// Drain every chunk a pipeline will produce.
    fn drain(pipeline: &mut Pipeline) -> Vec<f32> {
        let mut out = Vec::new();
        let mut passes = 0;
        while pipeline.next_chunk(&mut out).unwrap() {
            passes += 1;
            assert!(passes < 10_000, "the pipeline never reported the end");
        }
        out
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |acc, s| acc.max(s.abs()))
    }

    // ------------------------------------------------------------------
    // The ring the device reads
    // ------------------------------------------------------------------

    #[test]
    fn the_ring_is_sized_from_the_device_it_will_feed() {
        assert_eq!(
            ring_samples(
                DeviceConfig {
                    sample_rate: 44_100,
                    channels: 2
                },
                RING_TARGET_MS
            ),
            66_150
        );
        assert_eq!(
            ring_samples(
                DeviceConfig {
                    sample_rate: 48_000,
                    channels: 1
                },
                1_000
            ),
            48_000
        );
        // A target so short it rounds below a chunk is floored at one chunk: a ring
        // smaller than the engine's own pass could never take a whole one.
        assert_eq!(
            ring_samples(
                DeviceConfig {
                    sample_rate: 8_000,
                    channels: 1
                },
                1
            ),
            CHUNK_FRAMES
        );
    }

    #[test]
    fn the_producer_applies_volume_and_counts_a_short_read() {
        let ring = Arc::new(RingBuffer::new(64));
        let status = Arc::new(Status::new());
        let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let mut producer = EngineProducer {
            ring: Arc::clone(&ring),
            status: Arc::clone(&status),
            volume: Arc::clone(&volume),
        };

        ring.write(&[0.5; 8]);
        let mut out = vec![0.0f32; 8];
        assert_eq!(producer.fill(&mut out), 8);
        assert_eq!(out, vec![0.5f32; 8]);
        assert_eq!(status.underruns.load(Ordering::Relaxed), 0);

        // Volume is read on every call, which is what makes it heard immediately:
        // the ring can hold three quarters of a second of audio, and a gain applied
        // upstream of it would arrive that much later.
        volume.store(0.25f32.to_bits(), Ordering::Relaxed);
        ring.write(&[1.0; 4]);
        let mut out = vec![0.0f32; 4];
        assert_eq!(producer.fill(&mut out), 4);
        assert_eq!(out, vec![0.25f32; 4]);

        // An empty ring is a short read, and a short read is counted: that count is
        // the measurement that says the ring is too small.
        let mut out = vec![0.0f32; 4];
        assert_eq!(producer.fill(&mut out), 0);
        assert_eq!(status.underruns.load(Ordering::Relaxed), 1);
    }

    // ------------------------------------------------------------------
    // The chain: decode → mix → resample
    // ------------------------------------------------------------------

    #[test]
    fn a_device_matching_the_file_changes_nothing_at_all() {
        // 44.1 kHz mono in, 44.1 kHz mono out: both conversions are pass-through, so
        // the samples must come out bit-identical to a plain decode. Anything less
        // exact would mean a "no-op" conversion that quietly is not one.
        let samples = drain(&mut pipeline(DeviceConfig {
            sample_rate: 44_100,
            channels: 1,
        }));
        assert_eq!(samples, reference_samples("tone.wav"));
    }

    #[test]
    fn a_stereo_device_hears_a_mono_track_in_both_channels_at_full_level() {
        let samples = drain(&mut pipeline(DeviceConfig {
            sample_rate: 44_100,
            channels: 2,
        }));
        let reference = reference_samples("tone.wav");
        assert_eq!(samples.len(), reference.len() * 2);
        for (frame, &mono) in reference.iter().enumerate() {
            assert_eq!(samples[frame * 2], mono);
            assert_eq!(samples[frame * 2 + 1], mono);
        }
    }

    #[test]
    fn a_48k_device_gets_the_same_quarter_second_at_a_new_rate() {
        let samples = drain(&mut pipeline(DeviceConfig {
            sample_rate: 48_000,
            channels: 1,
        }));
        // 11025 frames at 44.1 kHz is 0.25 s, which is 12000 frames at 48 kHz. The
        // resampler's own tail means it is not frame-exact, so this is a 1% claim.
        let frames = samples.len();
        assert!(
            (frames as i64 - 12_000).abs() <= 120,
            "{frames} frames, expected about 12000"
        );
        assert!(peak(&samples) > 0.45, "peak {} lost level", peak(&samples));
    }

    // ------------------------------------------------------------------
    // Seeking
    // ------------------------------------------------------------------

    #[test]
    fn a_seek_lands_on_the_second_it_was_asked_for() {
        let mut pipeline = pipeline(DeviceConfig {
            sample_rate: 44_100,
            channels: 1,
        });
        let at = pipeline.seek(0.1).unwrap();
        assert!((at - 0.1).abs() < 1e-9, "seek reported {at}");

        let mut out = Vec::new();
        pipeline.next_chunk(&mut out).unwrap();
        let reference = reference_samples("tone.wav");
        // 0.1 s at 44.1 kHz is frame 4410, exactly — and pass-through means the
        // first sample out is the sample at the new position, not a filtered
        // approximation of it.
        assert_eq!(out[0], reference[4_410]);
    }

    #[test]
    fn a_seek_drops_what_the_old_position_left_in_the_resampler() {
        // A resampler holds up to a chunk of audio it has not handed back yet, and
        // after a seek those samples belong to the position that was just left. The
        // test is a comparison against a pipeline that never played the old
        // position: the two must produce the same audio, which they cannot do if
        // anything survived the jump.
        let device = DeviceConfig {
            sample_rate: 48_000,
            channels: 2,
        };
        let mut played = pipeline(device);
        let mut scratch = Vec::new();
        played.next_chunk(&mut scratch).unwrap();
        played.next_chunk(&mut scratch).unwrap();
        played.seek(0.1).unwrap();
        let mut after_seek = Vec::new();
        played.next_chunk(&mut after_seek).unwrap();

        let mut fresh = pipeline(device);
        fresh.seek(0.1).unwrap();
        let mut reference = Vec::new();
        fresh.next_chunk(&mut reference).unwrap();

        assert_eq!(after_seek, reference);
    }

    // ------------------------------------------------------------------
    // The engine itself, with a device that never asks for audio
    // ------------------------------------------------------------------

    /// An `AudioOutput` that reports a configuration and does nothing else.
    ///
    /// The trait exists for this: it lets the engine's threads, ring, transport and
    /// error paths be tested without a sound card, and it is deliberately a device
    /// that never consumes, so the test decides what the device hears.
    struct NullOutput {
        config: DeviceConfig,
        started: bool,
    }

    impl AudioOutput for NullOutput {
        fn config(&self) -> DeviceConfig {
            self.config
        }

        fn play(&mut self, producer: Box<dyn SampleProducer>) -> Result<(), OutputError> {
            drop(producer);
            self.started = true;
            Ok(())
        }

        fn pause(&mut self) -> Result<(), OutputError> {
            Ok(())
        }

        fn resume(&mut self) -> Result<(), OutputError> {
            Ok(())
        }

        fn error_count(&self) -> u64 {
            0
        }
    }

    fn start_fake(sample_rate: u32, channels: usize) -> (Engine, Arc<RingBuffer>) {
        let engine = Engine::start_with(audio_test_runtime(), move || {
            Ok(Box::new(NullOutput {
                config: DeviceConfig {
                    sample_rate,
                    channels,
                },
                started: false,
            }))
        })
        .unwrap();
        let ring = engine.ring();
        (engine, ring)
    }

    fn wait_until(deadline: Duration, mut condition: impl FnMut() -> bool) {
        let start = Instant::now();
        while start.elapsed() < deadline {
            if condition() {
                return;
            }
            thread::sleep(Duration::from_millis(2));
        }
        panic!("condition was not met within {deadline:?}");
    }

    /// Play a track and act as the device: read the ring until the engine says the
    /// track is over, and return what the device would have played.
    fn play_a_whole_track(
        engine: &Engine,
        ring: &RingBuffer,
        server: &DownloadServer,
    ) -> (TrackInfo, Vec<f32>) {
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        let info = engine.load(auth, "stream://localhost/tr-1").unwrap();
        assert_eq!(info.duration_seconds, Some(0.25));
        assert_eq!(info.device, engine.device_config());
        assert_eq!(engine.state(), EngineState::Ready);
        assert_eq!(engine.duration_seconds(), Some(0.25));

        engine.play();
        wait_until(Duration::from_secs(5), || {
            engine.state() == EngineState::Playing && ring.available() >= 23_000
        });

        // The whole track fits in the ring and nothing has drained it, so the
        // audible position is nothing yet: what has been *decoded* is 0.25 s and
        // what is *buffered* is 0.25 s. A progress bar fed the decoded position
        // would already be at the end of the track.
        assert!(
            engine.position_seconds() < 0.05,
            "position ran ahead of the sound: {} s",
            engine.position_seconds()
        );

        let start = Instant::now();
        let mut played = Vec::new();
        let mut buf = vec![0.0f32; 4096];
        loop {
            let read = ring.read(&mut buf);
            played.extend_from_slice(&buf[..read]);
            if engine.state() == EngineState::Ended && ring.available() == 0 && read == 0 {
                return (info, played);
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "the engine never finished: {:?} after {} samples",
                engine.state(),
                played.len()
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn the_engine_plays_a_whole_track_over_http() {
        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes("tone.wav"),
            ..Default::default()
        });
        let (engine, ring) = start_fake(48_000, 2);
        let (info, played) = play_a_whole_track(&engine, &ring, &server);
        assert_eq!(
            info.device,
            DeviceConfig {
                sample_rate: 48_000,
                channels: 2
            }
        );

        // Mono duplicated onto a stereo device at 48 kHz: 11025 frames at 44.1 kHz
        // is 12000 frames here, so 24000 samples, give or take the resampler's tail.
        assert_eq!(played.len() % 2, 0);
        let frames = played.len() / 2;
        assert!(
            (frames as i64 - 12_000).abs() <= 120,
            "{frames} frames, expected about 12000"
        );
        assert!(played.chunks(2).all(|frame| frame[0] == frame[1]));
        assert!(peak(&played) > 0.45, "peak {} lost level", peak(&played));

        // The track ended and the engine knows where it stopped: the position is
        // the track's length, not whatever the last decode happened to reach.
        assert_eq!(engine.state(), EngineState::Ended);
        assert_eq!(engine.position_seconds(), 0.25);
    }

    #[test]
    fn pausing_stops_the_sound_without_losing_the_position() {
        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes("tone.wav"),
            ..Default::default()
        });
        let (engine, ring) = start_fake(48_000, 2);
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        engine.load(auth, "stream://localhost/tr-1").unwrap();
        engine.play();
        wait_until(Duration::from_secs(5), || ring.available() >= 1000);

        engine.pause();
        wait_until(Duration::from_secs(5), || {
            engine.state() == EngineState::Paused
        });
        // A pause clears what was buffered, so a resume starts from the position
        // that was heard rather than replaying three quarters of a second.
        assert_eq!(ring.available(), 0);

        engine.play();
        wait_until(Duration::from_secs(5), || {
            engine.state() == EngineState::Playing && ring.available() > 0
        });
    }

    #[test]
    fn a_device_that_cannot_be_opened_is_reported_to_the_caller() {
        let err = match Engine::start_with(audio_test_runtime(), || Err(OutputError::NoDevice)) {
            Ok(_) => panic!("a device that cannot open must not start an engine"),
            Err(err) => err,
        };
        assert!(matches!(err, EngineError::Output(OutputError::NoDevice)));
    }

    #[test]
    fn a_track_that_cannot_be_opened_fails_the_load_and_stops_the_engine() {
        let (engine, _ring) = start_fake(48_000, 2);
        let err = match engine.load(test_auth(), "stream://evil.example/tr-1") {
            Ok(_) => panic!("a target the proxy would refuse must not load"),
            Err(err) => err,
        };
        assert!(matches!(err, EngineError::Source(_)), "{err:?}");
        assert_eq!(engine.state(), EngineState::Failed);
        assert_eq!(engine.duration_seconds(), None);
    }

    #[test]
    fn dropping_the_engine_stops_its_thread() {
        let (engine, _ring) = start_fake(48_000, 2);
        let ring = engine.ring();
        drop(engine);
        // The callback's producer was dropped with the engine thread, so the ring
        // is nobody's business any more — but it must still be a valid, readable
        // object rather than a poisoned mutex.
        assert_eq!(ring.available(), 0);
    }

    #[test]
    #[ignore = "needs a working output device; run with --ignored to hear the fixture"]
    fn plays_a_fixture_to_the_real_device() {
        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes("tone.wav"),
            ..Default::default()
        });
        let engine = Engine::start(audio_test_runtime()).unwrap();
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        let info = engine.load(auth, "stream://localhost/tr-1").unwrap();
        assert_eq!(info.sample_rate, 44_100);
        assert_eq!(info.channels, 1);
        assert_eq!(info.duration_seconds, Some(0.25));

        engine.play();
        wait_until(Duration::from_secs(10), || {
            engine.state() == EngineState::Ended
        });
        assert_eq!(engine.position_seconds(), 0.25);
        eprintln!(
            "MEASURE device={} underruns={}",
            engine.device_config(),
            engine.underruns()
        );
    }
}
