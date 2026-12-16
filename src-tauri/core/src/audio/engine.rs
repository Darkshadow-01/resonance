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
//! **Where each gain is applied, and why they are not in the same place.** The
//! dividing line is not "per-track versus global" but **dragged versus toggled**.
//! A volume slider is dragged, and the ring can hold three quarters of a second, so
//! a gain applied upstream of it would arrive that much later — the difference
//! between a slider that feels attached and one that feels laggy. So volume and the
//! equaliser are applied **at the consumer**, one atomic load and one multiply (plus
//! ten biquads) per sample, on the thread that already has the buffer. ReplayGain is
//! a *setting on a track*: it is chosen when the track is loaded, it never moves
//! while the track plays, and the ring is cleared at every track change anyway — so
//! it is applied in the decode pipeline, where the samples are the track's own and
//! the peak the spec talks about is the peak that was measured on them. Both halves
//! of that are load-bearing: a dragged control behind the ring is broken, and a
//! per-track constant in the audio thread would be control-plane traffic that the
//! audio thread has no reason to carry.
//!
//! **The ring is sized from the device, not from a guess.** `sample_rate × target`
//! at the device's own channel count, floored so a whole chunk always fits. The
//! target is a network-jitter budget rather than a latency one: it is the amount of
//! audio that can be held while a fetch stalls, and nothing has to be small because
//! a seek clears the ring and volume does not live in it.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tokio::runtime::Handle;

use super::decode::{DecodeError, TrackDecoder};
use super::dsp::{
    clamp_crossfade_seconds, clamp_gain_db, Crossfade, Eq, ReplayGainSettings, Transition,
    EQ_BANDS_HZ,
};
use super::mix::{ChannelMixer, ChannelTransform, MixError};
use super::output::{
    AudioOutput, CpalOutput, DeviceConfig, OutputDeviceMetadata, OutputError, SampleProducer,
};
use super::resample::{ResampleError, Resampler};
use super::source::{BlockSource, RangeFetcher, RingBuffer, SourceError};
use crate::subsonic_client::AuthConfig;
use crate::subsonic_source::SubsonicRangeFetcher;
use crate::track::TrackHandle;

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

/// User-selectable jitter buffer profile for desktop & AAudio playback stability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BufferProfile {
    #[default]
    Standard,
    HighStability,
}

impl BufferProfile {
    pub fn target_ms(self) -> u32 {
        match self {
            BufferProfile::Standard => RING_TARGET_MS,
            BufferProfile::HighStability => 1_500,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            BufferProfile::Standard => "standard",
            BufferProfile::HighStability => "high_stability",
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(raw: &str) -> Option<Self> {
        match raw.trim() {
            "standard" => Some(BufferProfile::Standard),
            "high_stability" | "highStability" | "high-stability" => {
                Some(BufferProfile::HighStability)
            }
            _ => None,
        }
    }

    pub fn from_target_ms(ms: u32) -> Self {
        if ms >= 1_200 {
            BufferProfile::HighStability
        } else {
            BufferProfile::Standard
        }
    }
}

/// Live ring occupancy and output reliability counters sampled lock-free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferHealth {
    pub buffer_profile: BufferProfile,
    pub buffer_target_ms: u32,
    pub ring_capacity_frames: usize,
    pub ring_available_frames: usize,
    pub ring_occupancy_pct: u8,
    pub underruns: u64,
    pub stream_errors: u64,
}

/// How long the engine sleeps when the ring will not take a whole chunk.
///
/// A back-off rather than a spin: the consumer is the device's callback, so the
/// only thing that can make room is time.
const RING_BACKOFF: Duration = Duration::from_millis(2);

/// `duration_ms` when the container does not declare one.
const UNKNOWN_MS: u64 = u64::MAX;

/// How many times one pass may top up `pending` before it gives up and backs off.
///
/// A chunk of decoded audio becomes less than a chunk of resampled output, so one
/// pass is not always enough — and a crossfade pulls from two chains that can each
/// hold a block back. Bounded because a pair that is starved on both sides must not
/// turn "produce nothing" into a spin.
const MAX_FILL_PASSES: usize = 4;

/// A track's length as the status reports it, in milliseconds.
fn duration_ms(duration_seconds: Option<f64>) -> u64 {
    duration_seconds.map_or(UNKNOWN_MS, |seconds| (seconds * 1000.0).round() as u64)
}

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
    /// A next track was queued with no current track for it to follow: a next track
    /// only means something at the end of one that is loaded.
    NoCurrentTrack,
    /// A hard cut was asked for at a seam. A hard cut is not a seam — it is what
    /// happens when a track is *loaded* while another one plays — so queueing one
    /// would mean either a fade nobody asked for or a silent no-op, and the caller is
    /// told instead.
    NotASeam,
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
            EngineError::NoCurrentTrack => {
                write!(f, "there is no track for a next one to follow")
            }
            EngineError::NotASeam => {
                write!(
                    f,
                    "a hard cut is not a seam: load the track instead of queueing it"
                )
            }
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
    /// The codec the engine actually decoded (`"flac"`, `"pcm_s24le"`, `"aac"`),
    /// not what the filename claimed.
    pub codec: &'static str,
    /// Bits per source sample, when the container declares it. `None` for lossy
    /// codecs, whose decoded float samples have no meaningful source depth.
    pub bits_per_sample: Option<u32>,
    /// Length as the container declares it. `None` when it declares none, which a
    /// stream served without a length really can.
    pub duration_seconds: Option<f64>,
    /// The device this engine was started on, so a caller can see the two rates
    /// that had to be joined.
    pub device: DeviceConfig,
    /// The gain that was actually applied for this track, in dB — after the
    /// preamp and after clip prevention pulled anything back. This is the number
    /// an honest UI shows ("ReplayGain −4.3 dB"), and it is reported rather than
    /// recomputed because the clip-prevention ceiling depends on the peak the
    /// server supplied.
    pub gain_db: f32,
    /// Active channel transform (`Passthrough`, `SurroundDownmix`, `MonoToStereo`, etc.).
    pub channel_transform: ChannelTransform,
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
    /// The decoded samples after the track's gain, when there is any. Only touched
    /// when the gain is not unity, and reused between chunks like `mixed`.
    scaled: Vec<f32>,
    /// The track's ReplayGain, resolved to one multiplier at open time.
    track_gain: f32,
    /// The same value in dB, for the caller's readout.
    gain_db: f32,
    /// The resampler's tail has been flushed, so the track is over.
    ended: bool,
    /// This chain's most recent device-rate samples, handed out borrowed so a
    /// crossfade can mix two streams without a second buffer.
    device_out: Vec<f32>,
    /// The track blending in over the end of this one, while a crossfade runs.
    mixing: Option<Incoming>,
}

/// A crossfade in progress.
///
/// Both sides keep their **own** filter and channel mapper, because that is the
/// only way two tracks can be converted at once: one resampler processes one
/// stream. They meet here, at the device's rate and channel count, and nowhere
/// earlier — which is also what puts the mix *before* the equaliser and the volume
/// in the consumer's path, so a dragged control still moves the whole blend.
struct Incoming {
    /// The track coming in. A whole chain, exactly like the one it is joining.
    chain: Box<Pipeline>,
    /// The equal-power envelope, ticked once per mixed frame.
    fade: Crossfade,
    /// Device samples pulled from the outgoing side but not yet mixed, because the
    /// other side had fewer ready. Both sides are mixed in step and a short pull on
    /// one must not truncate the other.
    old_lead: Vec<f32>,
    /// The same, for the incoming side.
    new_lead: Vec<f32>,
    /// The outgoing track ran out before the fade did.
    old_done: bool,
}

/// What one pull of the chain produced.
///
/// The middle state is what makes a gapless seam possible: the decoder is done but
/// the converter still holds audio, and it must **not** be flushed yet, because the
/// next track's samples continue through the very same filter. Without this state
/// the seam would have to choose between a hole and a fade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chunk {
    /// Samples were appended to `out`; the track is not over.
    More,
    /// The decoder is exhausted but nothing was flushed: the converter's tail is
    /// still inside it, waiting for either [`Pipeline::adopt`] or
    /// [`Pipeline::finish`].
    Exhausted,
    /// The stream is over and the converter's tail is in `out`.
    Ended,
}

impl Pipeline {
    /// Open `fetcher` and build the chain that reaches `device`.
    ///
    /// The fetcher is opened first and *then* the conversion is decided, because
    /// both facts it needs — the file's rate and its channel count — only exist
    /// once the container has been probed. `replay_gain` is resolved here rather
    /// than per sample: it is one multiplier for the whole track, and the peak it
    /// scales back from is a property of the recording.
    pub fn open<F: RangeFetcher + 'static>(
        fetcher: F,
        device: DeviceConfig,
        replay_gain: ReplayGainSettings,
    ) -> Result<Self, EngineError> {
        // Resolve the transport before the decoder reads anything. A server that
        // answers with its own error document sends bytes that are not the track,
        // and symphonia reports those as "no suitable format reader found" — the
        // same message a genuinely unsupported codec gets. Asking the fetcher
        // first keeps the two apart (ticket 60).
        fetcher.preflight()?;
        let decoder = TrackDecoder::open(Box::new(BlockSource::new(fetcher)), None)?;
        let track_rate = decoder.sample_rate();
        let track_channels = decoder.channels().max(1);
        if track_rate == 0 {
            return Err(EngineError::Decode(DecodeError::Unsupported(
                "the stream declares no sample rate".to_string(),
            )));
        }
        let mixer =
            ChannelMixer::with_layout(decoder.channel_layout(), track_channels, device.channels)?;
        let resampler = Resampler::new(track_rate, device.sample_rate, device.channels)?;
        Ok(Self {
            decode_buf: vec![0.0; CHUNK_FRAMES * track_channels],
            mixed: Vec::new(),
            scaled: Vec::new(),
            track_gain: replay_gain.linear_gain(),
            gain_db: replay_gain.resolved_db(),
            decoder,
            mixer,
            resampler,
            device,
            track_rate,
            track_channels,
            ended: false,
            device_out: Vec::new(),
            mixing: None,
        })
    }

    /// Blend the next track in over the last `seconds` of this one.
    ///
    /// The incoming track stays a whole chain — its own decoder, gain, filter and
    /// channel mapper — because one resampler processes one stream, and the two only
    /// meet at the device's rate. That is also where the mix sits relative to the
    /// consumer's controls: the equaliser and the volume are applied *after* it, so
    /// they still move the whole blend while a fade is running.
    ///
    /// Returns the fade length actually used, clamped to what a transition may be.
    /// A zero requests no fade at all, and the caller keeps its track for a seam.
    pub fn begin_crossfade(&mut self, next: Pipeline, seconds: f32) -> Result<f32, EngineError> {
        let seconds = clamp_crossfade_seconds(seconds);
        if seconds <= 0.0 {
            return Ok(0.0);
        }
        self.mixing = Some(Incoming {
            chain: Box::new(next),
            fade: Crossfade::new(seconds, self.device.sample_rate as f32),
            old_lead: Vec::new(),
            new_lead: Vec::new(),
            old_done: false,
        });
        Ok(seconds)
    }

    /// True while a crossfade is running.
    ///
    /// The track change a fade reports is the moment it *ends*: that is when the
    /// incoming track becomes the chain, and it is the only instant the outside world
    /// can call a track change.
    pub fn is_crossfading(&self) -> bool {
        self.mixing.is_some()
    }

    /// Frames of this track still to be decoded, when the container declares a length.
    ///
    /// `None` is not a detail: a fade has to start *before* a track ends, and a track
    /// with no declared end has no such moment. The gapless rule already refuses to
    /// fade a stream for the same reason, so the two agree.
    pub fn frames_remaining(&self) -> Option<u64> {
        let total = self.decoder.total_frames()?;
        Some(total.saturating_sub(self.decoder.position_frames()))
    }

    /// Decode, mix and resample one chunk, **appending** to `out`.
    ///
    /// Appending rather than overwriting because the caller owns one buffer per pass
    /// and may still be holding a partial one that the ring would not take.
    ///
    /// [`Chunk::Exhausted`] stops one step short of the end of the stream on purpose:
    /// see the type's documentation and [`Pipeline::finish`].
    pub fn next_chunk(&mut self, out: &mut Vec<f32>) -> Result<Chunk, EngineError> {
        if self.ended {
            return Ok(Chunk::Ended);
        }
        let (produced, samples) = self.produce_device_chunk()?;
        if !produced {
            // Deliberately *not* flushed here. `flush` zero-pads the tail, which is
            // right for the end of a stream and wrong for a gapless seam, where the
            // next track's samples continue through this filter — so the decision is
            // handed to the caller, which is the only place that knows whether a next
            // track exists (ADR-0005, 19e item 19).
            return Ok(Chunk::Exhausted);
        }
        out.extend_from_slice(samples);
        Ok(Chunk::More)
    }

    /// Pull one chunk into `lead` if it is empty, so a mixer has both sides in hand.
    ///
    /// Stops when the side is either non-empty or out of audio — a resampler that is
    /// holding a partial block will never give it up without more input or a flush,
    /// so an empty lead after this means nothing more can ever come from that side.
    fn fill_lead(lead: &mut Vec<f32>, from: &mut Pipeline) -> Result<(), EngineError> {
        while lead.is_empty() {
            if !from.push_device_chunk(lead)? {
                break;
            }
        }
        Ok(())
    }

    /// Decode, apply the track's gain, map the channels and resample one chunk,
    /// **appending** it to `out` at the device's rate and channel count.
    ///
    /// `Ok(false)` means the decoder has nothing left, which is *not* the end of the
    /// track: the converter may still be holding a tail, and only the caller can say
    /// what happens next. Split out from [`Pipeline::next_chunk`] because a crossfade
    /// needs this for two tracks at once.
    fn push_device_chunk(&mut self, out: &mut Vec<f32>) -> Result<bool, EngineError> {
        let frames = self.decoder.decode_into(&mut self.decode_buf)?;
        if frames == 0 {
            return Ok(false);
        }
        let track_samples = &self.decode_buf[..frames * self.track_channels];
        // The track's own level first, on the samples the peak was measured from,
        // then the conversions. A unity gain is the common case and is a borrow, not
        // a copy — ReplayGain is off by default and most files carry no tags.
        let gain = self.track_gain;
        let gained: &[f32] = if gain == 1.0 {
            track_samples
        } else {
            self.scaled.clear();
            self.scaled
                .extend(track_samples.iter().map(|sample| sample * gain));
            &self.scaled
        };
        let mixed: &[f32] = if self.mixer.is_passthrough() {
            gained
        } else {
            self.mixed.clear();
            self.mixer.process_into(gained, &mut self.mixed)?;
            &self.mixed
        };
        let resampled = self.resampler.process(mixed)?;
        out.extend_from_slice(&resampled);
        Ok(true)
    }

    /// Produce the next chunk of device-rate samples, borrowed from this chain.
    ///
    /// The `bool` is "the decoder had audio", not "the buffer is non-empty": the
    /// resampler holds a partial block back, so a chunk can produce nothing at all
    /// and still not be the end of the track. Only the first of those is an end.
    fn produce_device_chunk(&mut self) -> Result<(bool, &[f32]), EngineError> {
        if self.mixing.is_some() {
            return self.mix_crossfade();
        }
        // Taken and put back so the buffer can be borrowed by the producer without
        // borrowing all of `self` twice.
        let mut out = std::mem::take(&mut self.device_out);
        out.clear();
        let produced = self.push_device_chunk(&mut out)?;
        self.device_out = out;
        Ok((produced, &self.device_out))
    }

    /// One pass of a crossfade: pull from both tracks, mix what both have, tick the
    /// envelope.
    ///
    /// The envelope is ticked **once per frame**, not once per pass, so the fade
    /// lasts the length the caller asked for however the pulls happen to divide up.
    ///
    /// It ends when either the envelope is spent or the incoming track runs out
    /// first, and in both cases the incoming track *becomes* the chain — with its own
    /// filter, mid-stream, and its resampler's tail still inside it, so the ordinary
    /// end-of-track rules still apply to it afterwards. What is left of the outgoing
    /// side is dropped: that tail is what a crossfade is for.
    fn mix_crossfade(&mut self) -> Result<(bool, &[f32]), EngineError> {
        let channels = self.device.channels;
        let Some(mut incoming) = self.mixing.take() else {
            return Ok((false, &[]));
        };
        self.device_out.clear();

        loop {
            if incoming.fade.is_done() {
                break;
            }
            // Nothing can be mixed without the incoming side; if it is out of audio
            // the fade is over early, which is what a track shorter than the fade
            // gets.
            Self::fill_lead(&mut incoming.new_lead, &mut incoming.chain)?;
            if incoming.new_lead.is_empty() {
                break;
            }
            if !incoming.old_done {
                Self::fill_lead(&mut incoming.old_lead, self)?;
                // Out of audio, and its held-back tail will never be released without
                // a flush — so it is out of this fade, and the rest of the envelope
                // rides on the incoming track alone rather than cutting it in.
                incoming.old_done = incoming.old_lead.is_empty();
            }

            let new_frames = incoming.new_lead.len() / channels;
            let frames = if incoming.old_done {
                new_frames
            } else {
                (incoming.old_lead.len() / channels).min(new_frames)
            };
            // The envelope's length is exact, so a pull must not overshoot it: the
            // last pass would otherwise mix a few frames at the clamped end gains,
            // where `cos(π/2)` is small rather than zero — an inaudible residue, but
            // not the sample-for-sample handover this is supposed to be.
            let left = (incoming.fade.total_samples() - incoming.fade.position()) as usize;
            let frames = frames.min(left);
            if frames == 0 {
                break;
            }
            for frame in 0..frames {
                let (out_gain, in_gain) = incoming.fade.gains();
                for channel in 0..channels {
                    let old = if incoming.old_done {
                        0.0
                    } else {
                        incoming.old_lead[frame * channels + channel]
                    };
                    let new = incoming.new_lead[frame * channels + channel];
                    self.device_out.push(old * out_gain + new * in_gain);
                }
                incoming.fade.advance();
            }
            let consumed = frames * channels;
            incoming.new_lead.drain(..consumed);
            if !incoming.old_done {
                incoming.old_lead.drain(..consumed);
            }
        }

        // The envelope is spent, so the incoming track's leftovers are at full
        // incoming gain and are emitted verbatim before it takes over the chain.
        let mut chain = *incoming.chain;
        chain.device_out = std::mem::take(&mut self.device_out);
        chain.device_out.extend_from_slice(&incoming.new_lead);
        *self = chain;
        Ok((true, &self.device_out))
    }

    /// Flush the converter's tail at the end of the stream, once.
    ///
    /// The mirror of [`Chunk::Exhausted`]: this is the caller saying "nothing
    /// follows", which is when zero-padding the tail is the right answer rather
    /// than a fade at a seam. Idempotent — a second call adds nothing.
    pub fn finish(&mut self, out: &mut Vec<f32>) -> Result<(), EngineError> {
        if self.ended {
            return Ok(());
        }
        self.ended = true;
        let tail = self.resampler.flush()?;
        out.extend_from_slice(&tail);
        Ok(())
    }

    /// Hand the chain over to `next`, returning nothing of the track that ends.
    ///
    /// This is the seam, and the whole point is what it *keeps*: when the two tracks
    /// have the same rate and channel count — the ordinary case, since an album is
    /// mastered as one thing — the resampler and the channel mapper are **not
    /// rebuilt**, so the next track's samples continue through the same filter. The
    /// seam is then not "joined up" at all: it is the same stream, and the result is
    /// bit-identical to having decoded the two files back to back. Flushing instead
    /// would zero-pad the tail and restart the filter, i.e. a few milliseconds of
    /// fade and a filter transient at every album boundary.
    ///
    /// A rate or channel-count change cannot flow through one converter, so the old
    /// one is flushed and a new one built: the seam then costs the converter's
    /// zero-padded tail — a few milliseconds, no silence — which is the honest price
    /// of a rate change mid-album and is recorded as a limit rather than hidden.
    pub fn adopt(&mut self, next: Pipeline, out: &mut Vec<f32>) -> Result<(), EngineError> {
        if !(next.track_rate == self.track_rate
            && next.track_channels == self.track_channels
            && next.decoder.channel_layout() == self.decoder.channel_layout())
        {
            let tail = self.resampler.flush()?;
            out.extend_from_slice(&tail);
            self.resampler = Resampler::new(
                next.track_rate,
                self.device.sample_rate,
                self.device.channels,
            )?;
            self.mixer = ChannelMixer::with_layout(
                next.decoder.channel_layout(),
                next.track_channels,
                self.device.channels,
            )?;
        }

        // The new track's own decoder and buffers in every case: the buffers are
        // sized from the channel count that just became current, and the two chains
        // are interchangeable.
        self.decoder = next.decoder;
        self.decode_buf = next.decode_buf;
        self.mixed = next.mixed;
        self.scaled = next.scaled;
        self.track_rate = next.track_rate;
        self.track_channels = next.track_channels;
        self.track_gain = next.track_gain;
        self.gain_db = next.gain_db;
        self.ended = false;
        Ok(())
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

    /// Re-target the channel mapper and resampler to a newly selected output
    /// device without dropping [`TrackDecoder`].
    ///
    /// Builds the new mixer and resampler before mutating `self`, so a
    /// rejected configuration (for example, an unsupported channel count) leaves
    /// the current pipeline intact. If a crossfade is in progress, the incoming
    /// chain is reconfigured recursively and the fade envelope is rescaled.
    pub fn reconfigure_device(&mut self, device: DeviceConfig) -> Result<(), EngineError> {
        if device == self.device {
            return Ok(());
        }
        let old_rate = self.device.sample_rate;
        let new_mixer = ChannelMixer::with_layout(
            self.decoder.channel_layout(),
            self.track_channels,
            device.channels,
        )?;
        let new_resampler = Resampler::new(self.track_rate, device.sample_rate, device.channels)?;
        if let Some(incoming) = self.mixing.as_mut() {
            incoming.chain.reconfigure_device(device)?;
            incoming
                .fade
                .retarget_sample_rate(old_rate, device.sample_rate);
            incoming.old_lead.clear();
            incoming.new_lead.clear();
        }
        self.mixer = new_mixer;
        self.resampler = new_resampler;
        self.device = device;
        self.mixed.clear();
        self.device_out.clear();
        Ok(())
    }

    /// The gain applied to this track, in dB — the resolved ReplayGain, after the
    /// preamp and after clip prevention.
    pub fn track_gain_db(&self) -> f32 {
        self.gain_db
    }

    /// Active channel mapping for this track onto the output device.
    pub fn channel_transform(&self) -> ChannelTransform {
        self.mixer.transform()
    }
}

/// The equaliser's control plane: what a UI writes, and the only part of the EQ the
/// audio thread does not own.
///
/// Ten atomic gains rather than a command, because an EQ slider is **dragged**:
/// sending it through the command channel would make it wait behind a decode pass
/// and then behind whatever is already in the ring — the same mistake as applying
/// volume upstream, one layer down. The audio thread reads them once per period and
/// rebuilds only when something changed.
struct EqControl {
    gains: [AtomicU32; EQ_BANDS_HZ.len()],
    dirty: AtomicBool,
    /// Bumped when the filter's memory must be discarded — a seek, a track change.
    /// A counter rather than a flag, so two resets in quick succession cannot
    /// collapse into one and leave stale ringing behind.
    resets: AtomicU64,
}

impl EqControl {
    fn new() -> Self {
        Self {
            gains: std::array::from_fn(|_| AtomicU32::new(0.0f32.to_bits())),
            dirty: AtomicBool::new(false),
            resets: AtomicU64::new(0),
        }
    }

    /// Set one band. An out-of-range index is ignored and the gain is clamped to
    /// ±[`super::dsp::EQ_MAX_GAIN_DB`] — the same rules [`Eq::set_gain_db`] applies,
    /// so a persisted preset that can hold a bad value still cannot reach a filter.
    fn set_band(&self, band: usize, gain_db: f32) {
        let Some(cell) = self.gains.get(band) else {
            return;
        };
        cell.store(clamp_gain_db(gain_db).to_bits(), Ordering::Relaxed);
        self.dirty.store(true, Ordering::Release);
    }

    /// Set a whole preset at once. A short slice leaves the following bands at
    /// whatever they were, matching [`Eq::set_all_gains_db`]; a long one is truncated
    /// to the ten bands that exist.
    fn set_bands(&self, gains_db: &[f32]) {
        for (band, gain) in gains_db.iter().take(EQ_BANDS_HZ.len()).enumerate() {
            self.gains[band].store(clamp_gain_db(*gain).to_bits(), Ordering::Relaxed);
        }
        self.dirty.store(true, Ordering::Release);
    }

    /// The ten band gains as last written — for a UI that wants to read back what it
    /// set, and for tests.
    fn bands(&self) -> [f32; EQ_BANDS_HZ.len()] {
        std::array::from_fn(|band| f32::from_bits(self.gains[band].load(Ordering::Relaxed)))
    }

    /// Take the pending change, if there is one.
    ///
    /// The **release** store that sets the flag and the **acquire** swap that clears it
    /// are what make ten separate atomics safe to read as one value: the writer sets
    /// the flag after the gains, so a reader that sees the flag sees every gain
    /// written before it. Relaxed on both sides would be a real bug, not a
    /// theoretical one — the audio thread could read an older value for one band,
    /// rebuild from a mixture of two presets, and never look again, because the flag
    /// is now clear and nothing else will change.
    fn take_dirty(&self) -> Option<[f32; EQ_BANDS_HZ.len()]> {
        if !self.dirty.swap(false, Ordering::Acquire) {
            return None;
        }
        Some(self.bands())
    }

    /// Ask the audio thread to forget the filter's memory on its next period.
    fn request_reset(&self) {
        self.resets.fetch_add(1, Ordering::Relaxed);
    }
}

/// The consumer side of the ring: what the device's callback reads.
///
/// Volume and the equaliser are applied here rather than upstream so a dragged
/// control is heard immediately: the ring can hold three quarters of a second, and a
/// gain applied before it would arrive that much later. The gains are atomics so the
/// audio thread never takes a lock to read them, and coefficients are rebuilt only
/// when a band actually changed.
pub struct EngineProducer {
    ring: Arc<RingBuffer>,
    status: Arc<Status>,
    volume: Arc<AtomicU32>,
    /// The ten biquads, owned here because their state advances per sample.
    eq: Eq,
    eq_control: Arc<EqControl>,
    /// The reset counter this producer has already honoured.
    eq_reset_seen: u64,
}

impl SampleProducer for EngineProducer {
    fn fill(&mut self, out: &mut [f32]) -> usize {
        // `None` means the decode thread holds the lock, which is the same thing as
        // an empty ring from here: render silence rather than wait, because this
        // thread has a deadline.
        let read = self.ring.try_read(out).unwrap_or(0);

        // The control plane, twice: a preset change, and a request to forget the
        // filter's memory. Both are reads of an atomic in the steady state.
        if let Some(gains) = self.eq_control.take_dirty() {
            self.eq.set_all_gains_db(&gains);
        }
        let resets = self.eq_control.resets.load(Ordering::Relaxed);
        if resets != self.eq_reset_seen {
            // A seek or a track change: the filter's memory belongs to audio that is
            // no longer in the ring, and ringing it out over the new position is a
            // click at the exact moment the listener is listening for one.
            self.eq.reset();
            self.eq_reset_seen = resets;
        }

        if read > 0 {
            if !self.eq.is_flat() {
                self.eq.process_interleaved(&mut out[..read]);
            }
            // After the EQ, not before: the EQ can boost past full scale, and a
            // scalar applied afterwards is what lets the listener pull a clipped
            // boost back below the device's saturating conversion.
            let gain = f32::from_bits(self.volume.load(Ordering::Relaxed));
            if gain != 1.0 {
                for sample in &mut out[..read] {
                    *sample *= gain;
                }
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
    stream_errors: AtomicU64,
    buffer_target_ms: AtomicU32,
    /// How many tracks have started in this stream. Bumped by `load` and by a
    /// gapless seam, because a seam is a track change that no caller asked for and
    /// nothing else in the status would show it: the state stays `Playing` and only
    /// the duration and the position move.
    track_generation: AtomicU64,
}

impl Status {
    fn new(buffer_target_ms: u32) -> Self {
        Self {
            state: AtomicU8::new(EngineState::Idle as u8),
            position_ms: AtomicU64::new(0),
            duration_ms: AtomicU64::new(UNKNOWN_MS),
            underruns: AtomicU64::new(0),
            stream_errors: AtomicU64::new(0),
            buffer_target_ms: AtomicU32::new(buffer_target_ms),
            track_generation: AtomicU64::new(0),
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
/// path free of channels. Gains are not here at all — volume and the equaliser are
/// a control plane of atomics applied at the consumer, because they must move while
/// audio is in flight and a command would arrive a ring-depth late.
enum Command {
    Load {
        auth: AuthConfig,
        track: TrackHandle,
        replay_gain: ReplayGainSettings,
        reply: Sender<Result<TrackInfo, EngineError>>,
    },
    /// Open the track that follows the current one, so the seam costs nothing when
    /// it arrives. The controller decides *what* is next and *how* the two should
    /// join (its gapless rule is the only place that knows); the chain decides the
    /// mechanics.
    QueueNext {
        auth: AuthConfig,
        track: TrackHandle,
        replay_gain: ReplayGainSettings,
        transition: Transition,
        crossfade_seconds: f32,
        reply: Sender<Result<TrackInfo, EngineError>>,
    },
    /// Forget a queued next track — the user skipped, so there is a different next
    /// track now (or none).
    ClearNext,
    /// Open and switch to a replacement audio output without dropping the decode
    /// pipeline, rolling back to the previous output if open or stream start fails.
    SwitchOutput {
        open: Box<dyn FnOnce() -> Result<Box<dyn AudioOutput>, OutputError> + Send>,
        reply: Sender<Result<(DeviceConfig, OutputDeviceMetadata), EngineError>>,
    },
    SetBufferProfile(BufferProfile),
    Play,
    Pause,
    Seek(f64),
    Stop,
    Shutdown,
}

/// Shared snapshot of the active output and ring buffer read by control-plane callers.
struct ActiveOutputState {
    device: DeviceConfig,
    metadata: OutputDeviceMetadata,
    ring: Arc<RingBuffer>,
}

/// The engine thread's own state, owned by that thread and nothing else.
/// The track waiting behind the current one, and how the two should join.
///
/// The transition is carried, not guessed: the engine cannot infer whether an album
/// is advancing or a finger hit "next", and it cannot know a listener's settings, so
/// the caller's gapless rule decides and this is the answer travelling with the
/// track it applies to.
struct QueuedNext {
    pipeline: Pipeline,
    transition: Transition,
    crossfade_seconds: f32,
}

struct Running {
    output: Box<dyn AudioOutput>,
    device: DeviceConfig,
    ring: Arc<RingBuffer>,
    active_output: Arc<RwLock<ActiveOutputState>>,
    status: Arc<Status>,
    volume: Arc<AtomicU32>,
    eq: Arc<EqControl>,
    runtime: Handle,
    pipeline: Option<Pipeline>,
    /// The track that follows the current one, already opened, so the seam costs
    /// nothing when it arrives. The controller decides *what* is next and how it
    /// should join; the chain decides the mechanics.
    next: Option<QueuedNext>,
    /// Whether `next` is populated, readable from the caller's thread without
    /// waiting for the engine (which may be blocked opening a track).
    next_queued: Arc<AtomicBool>,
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
            Command::Load {
                auth,
                track,
                replay_gain,
                reply,
            } => {
                self.status.set(EngineState::Loading);
                let result = self.load(auth, track, replay_gain);
                match &result {
                    Ok(info) => {
                        self.status
                            .duration_ms
                            .store(duration_ms(info.duration_seconds), Ordering::Relaxed);
                        self.status.position_ms.store(0, Ordering::Relaxed);
                        self.status.track_generation.fetch_add(1, Ordering::Relaxed);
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
            Command::QueueNext {
                auth,
                track,
                replay_gain,
                transition,
                crossfade_seconds,
                reply,
            } => {
                let result = if self.pipeline.is_some() {
                    self.queue_next(auth, track, replay_gain, transition, crossfade_seconds)
                } else {
                    Err(EngineError::NoCurrentTrack)
                };
                let _ = reply.send(result);
            }
            Command::ClearNext => {
                self.next = None;
                self.next_queued.store(false, Ordering::Relaxed);
            }
            Command::SwitchOutput { open, reply } => {
                let result = self.switch_output(open);
                let _ = reply.send(result);
            }
            Command::SetBufferProfile(profile) => {
                self.set_buffer_profile(profile);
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
                    // The filters' memory belongs to the audio that was just left.
                    self.eq.request_reset();
                    self.status
                        .position_ms
                        .store((at * 1000.0).round() as u64, Ordering::Relaxed);
                }
            }
            Command::Stop => {
                self.playing = false;
                self.pipeline = None;
                self.next = None;
                self.next_queued.store(false, Ordering::Relaxed);
                self.pending.clear();
                self.ring.clear();
                self.finished = false;
                self.eq.request_reset();
                self.status.position_ms.store(0, Ordering::Relaxed);
                self.status.duration_ms.store(UNKNOWN_MS, Ordering::Relaxed);
                self.status.set(EngineState::Idle);
                self.stream_pause()?;
            }
            Command::Shutdown => return Ok(false),
        }
        self.status
            .stream_errors
            .store(self.output.error_count(), Ordering::Relaxed);
        Ok(true)
    }

    /// Build the chain for one track. Blocks on the fetch and the container probe.
    fn load(
        &mut self,
        auth: AuthConfig,
        track: TrackHandle,
        replay_gain: ReplayGainSettings,
    ) -> Result<TrackInfo, EngineError> {
        let fetcher = SubsonicRangeFetcher::new(auth, track, self.runtime.clone());
        let pipeline = Pipeline::open(fetcher, self.device, replay_gain)?;
        let info = TrackInfo {
            sample_rate: pipeline.decoder.sample_rate(),
            channels: pipeline.decoder.channels(),
            codec: pipeline.decoder.codec(),
            bits_per_sample: pipeline.decoder.bits_per_sample(),
            duration_seconds: pipeline.duration_seconds(),
            device: self.device,
            gain_db: pipeline.track_gain_db(),
            channel_transform: pipeline.channel_transform(),
        };
        self.pipeline = Some(pipeline);
        self.pending.clear();
        self.ring.clear();
        self.finished = false;
        self.playing = false;
        // A skip makes whatever was queued the wrong next track; the caller queues
        // the new one when it knows it. Leaving it would play the wrong song at the
        // end of the new track.
        self.next = None;
        self.next_queued.store(false, Ordering::Relaxed);
        // Whatever the filters were ringing from the last track belongs to it.
        self.eq.request_reset();
        Ok(info)
    }

    /// Open the track that follows the current one, ready for the seam.
    ///
    /// Blocking, like `load`, and that is the point: the fetch and the container
    /// probe happen *now*, while there is still a track's worth of audio to play, so
    /// the seam itself costs nothing but a decoder swap. It does not touch the ring,
    /// the position or the playing track.
    fn queue_next(
        &mut self,
        auth: AuthConfig,
        track: TrackHandle,
        replay_gain: ReplayGainSettings,
        transition: Transition,
        crossfade_seconds: f32,
    ) -> Result<TrackInfo, EngineError> {
        if transition == Transition::HardCut {
            // A hard cut is not a seam: it is what happens when a track is *loaded*
            // while another plays. Queueing one would mean either a fade nobody asked
            // for or a silent no-op, so the caller is told instead of guessed at.
            return Err(EngineError::NotASeam);
        }
        let fetcher = SubsonicRangeFetcher::new(auth, track, self.runtime.clone());
        let pipeline = Pipeline::open(fetcher, self.device, replay_gain)?;
        let info = TrackInfo {
            sample_rate: pipeline.decoder.sample_rate(),
            channels: pipeline.decoder.channels(),
            codec: pipeline.decoder.codec(),
            bits_per_sample: pipeline.decoder.bits_per_sample(),
            duration_seconds: pipeline.duration_seconds(),
            device: self.device,
            gain_db: pipeline.track_gain_db(),
            channel_transform: pipeline.channel_transform(),
        };
        self.next = Some(QueuedNext {
            pipeline,
            transition,
            crossfade_seconds,
        });
        self.next_queued.store(true, Ordering::Relaxed);
        Ok(info)
    }

    fn set_buffer_profile(&mut self, profile: BufferProfile) {
        let target_ms = profile.target_ms();
        self.status
            .buffer_target_ms
            .store(target_ms, Ordering::Relaxed);
        if !self.stream_started || !self.stream_playing {
            let new_ring = Arc::new(RingBuffer::new(ring_samples(self.device, target_ms)));
            self.ring = Arc::clone(&new_ring);
            if !self.stream_playing {
                self.stream_started = false;
            }
            if let Ok(mut guard) = self.active_output.write() {
                guard.ring = new_ring;
            }
        }
    }

    /// Produce and write one pass. `Ok(false)` means nothing moved, so the caller
    /// should back off rather than spin.
    fn produce(&mut self) -> Result<bool, EngineError> {
        self.status
            .stream_errors
            .store(self.output.error_count(), Ordering::Relaxed);
        if self.pipeline.is_none() {
            // Nothing to play: the caller asked to play an empty engine.
            self.playing = false;
            return Ok(false);
        }

        // A seam that had nothing to flush produces no samples of its own, and a
        // crossfade can pull from two sides and still hand back nothing in a pass, so
        // this runs more than once. Bounded rather than `while`, because "produced
        // nothing" must not become an unbounded spin on a starved pair — the caller's
        // back-off is the honest answer to that.
        let mut passes = 0;
        while self.pending.is_empty() && !self.finished && passes < MAX_FILL_PASSES {
            passes += 1;
            if !self.fill_pending()? {
                break;
            }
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

    /// Put at least one chunk in `pending`, starting a crossfade or joining a queued
    /// next track if this one is out. `Ok(false)` means nothing more is coming.
    fn fill_pending(&mut self) -> Result<bool, EngineError> {
        let Some(pipeline) = self.pipeline.as_mut() else {
            return Ok(false);
        };

        // A fade starts *before* the track ends — the whole difference between a fade
        // and a cut — so it is checked on every pass rather than at exhaustion. Only
        // for a fade the caller asked for, and only when the track has a declared
        // length: the moment to start is the one thing a fade needs and the one thing
        // an open-ended stream does not have, so a stream joins seamlessly instead.
        let start_fade = match self.next.as_ref() {
            Some(queued) if queued.transition == Transition::Crossfade => {
                let seconds = clamp_crossfade_seconds(queued.crossfade_seconds);
                seconds > 0.0
                    && pipeline.frames_remaining().is_some_and(|remaining| {
                        // A chunk of slack: this is checked once per pass, and a pass
                        // can consume a whole chunk.
                        remaining
                            <= (seconds * pipeline.track_rate as f32) as u64 + CHUNK_FRAMES as u64
                    })
            }
            _ => false,
        };
        if start_fade {
            if let Some(queued) = self.next.take() {
                pipeline.begin_crossfade(queued.pipeline, queued.crossfade_seconds)?;
                self.next_queued.store(false, Ordering::Relaxed);
            }
        }

        let was_crossfading = pipeline.is_crossfading();
        let chunk = pipeline.next_chunk(&mut self.pending)?;
        // The envelope is spent, so the incoming track is the one playing now. That
        // instant — not the start of the fade — is the track change.
        let crossed = was_crossfading && !pipeline.is_crossfading();

        match chunk {
            Chunk::More => {
                if crossed {
                    self.report_track_change();
                }
                Ok(true)
            }
            Chunk::Ended => {
                self.finished = true;
                Ok(false)
            }
            Chunk::Exhausted => {
                let Some(queued) = self.next.take() else {
                    // Nothing follows, so this is the end of the stream and the
                    // converter's tail — which the seam path deliberately left in
                    // place — is flushed here.
                    pipeline.finish(&mut self.pending)?;
                    self.finished = true;
                    return Ok(false);
                };

                pipeline.adopt(queued.pipeline, &mut self.pending)?;
                self.next_queued.store(false, Ordering::Relaxed);
                self.report_track_change();
                Ok(true)
            }
        }
    }

    /// Record that a different track is playing now.
    ///
    /// A seam is a track change the caller did not ask for, and the state machine
    /// cannot show it — the state stays `Playing` — so this is the only form the
    /// outside world can see it in: the duration, the position and the generation
    /// counter move. It is reported when the change is *produced*, which is up to one
    /// ring-depth (750 ms) before it is heard; the position clamps at zero across that
    /// overlap rather than running into the previous track's tail, and the
    /// audible-clock refinement is ticket 55.
    fn report_track_change(&self) {
        self.status.track_generation.fetch_add(1, Ordering::Relaxed);
        self.status.position_ms.store(0, Ordering::Relaxed);
        let duration = self.pipeline.as_ref().and_then(Pipeline::duration_seconds);
        self.status
            .duration_ms
            .store(duration_ms(duration), Ordering::Relaxed);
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

    fn build_producer(&self, ring: &Arc<RingBuffer>, device: DeviceConfig) -> EngineProducer {
        // Seed the freshly constructed biquads with the active EQ bands so EQ
        // persists immediately across device switches and stream restarts.
        let mut eq = Eq::new(device.sample_rate as f32, device.channels.max(1));
        eq.set_all_gains_db(&self.eq.bands());
        EngineProducer {
            ring: Arc::clone(ring),
            status: Arc::clone(&self.status),
            volume: Arc::clone(&self.volume),
            eq,
            eq_control: Arc::clone(&self.eq),
            // Start from the current counter: a fresh filter has nothing to
            // forget, so an old request should not be honoured twice.
            eq_reset_seen: self.eq.resets.load(Ordering::Relaxed),
        }
    }

    /// Open a new output device BEFORE tearing down the old one, reconfiguring
    /// the live decode pipeline and rolling back to the previous output if open,
    /// reconfiguration, or starting the new stream fails.
    ///
    /// Platform compromise for seamlessness: `old_ring` can hold up to
    /// `RING_TARGET_MS` (750 ms) of unplayed samples at the previous device's
    /// rate/channels. Rather than dropping playback or jumping 750 ms ahead,
    /// switching seeks `pipeline` back to the last audible `position_ms` on
    /// seekable sources; on non-seekable streams it gracefully continues from
    /// the decoder's current frame position. On Linux ALSA `hw:` exclusive
    /// nodes or WASAPI exclusive drivers (not used here — cpal opens WASAPI in
    /// shared mode), two streams to the same hardware device could contend;
    /// callers skip reopening when target ID already matches the active device.
    fn switch_output(
        &mut self,
        open: Box<dyn FnOnce() -> Result<Box<dyn AudioOutput>, OutputError> + Send>,
    ) -> Result<(DeviceConfig, OutputDeviceMetadata), EngineError> {
        // Step 1: open the replacement output while the current stream stays intact.
        let mut new_output = open()?;
        let new_device = new_output.config();
        let new_meta = new_output.metadata();

        let old_device = self.device;
        let old_ring = Arc::clone(&self.ring);
        let old_pending = std::mem::take(&mut self.pending);
        let old_finished = self.finished;
        let was_playing = self.playing;
        let was_stream_playing = self.stream_playing;
        let was_active_position =
            self.pipeline.is_some() && (was_playing || self.status.get() == EngineState::Paused);
        let audible_sec = self.status.position_ms.load(Ordering::Relaxed) as f64 / 1000.0;

        let target_ms = self.status.buffer_target_ms.load(Ordering::Relaxed);
        let new_ring = Arc::new(RingBuffer::new(ring_samples(new_device, target_ms)));

        // Step 2: adapt active & queued decode chains without dropping decoders.
        if let Some(pipeline) = self.pipeline.as_mut() {
            if let Err(err) = pipeline.reconfigure_device(new_device) {
                self.pending = old_pending;
                return Err(err);
            }
            if was_active_position && !old_finished {
                // Rewind decoder to audible position so discarding `old_ring` does not
                // skip ahead. Non-seekable streams keep their current decoder frame.
                let _ = pipeline.seek(audible_sec);
            }
        }
        if let Some(queued) = self.next.as_mut() {
            if let Err(err) = queued.pipeline.reconfigure_device(new_device) {
                if let Some(pipeline) = self.pipeline.as_mut() {
                    let _ = pipeline.reconfigure_device(old_device);
                    if was_active_position && !old_finished {
                        let _ = pipeline.seek(audible_sec);
                    }
                }
                self.pending = old_pending;
                return Err(err);
            }
        }

        // Step 3: if audio is actively playing, start the new stream BEFORE
        // dropping the old one; if `new_output.play()` fails, roll everything back.
        if was_stream_playing {
            let producer = self.build_producer(&new_ring, new_device);
            if let Err(err) = new_output.play(Box::new(producer)) {
                if let Some(pipeline) = self.pipeline.as_mut() {
                    let _ = pipeline.reconfigure_device(old_device);
                    if was_active_position && !old_finished {
                        let _ = pipeline.seek(audible_sec);
                    }
                }
                if let Some(queued) = self.next.as_mut() {
                    let _ = queued.pipeline.reconfigure_device(old_device);
                }
                self.pending = old_pending;
                self.finished = old_finished;
                self.ring = old_ring;
                self.device = old_device;
                return Err(EngineError::Output(err));
            }
        }

        // Step 4: commit new output, ring, and metadata, then drop the old output.
        self.device = new_device;
        self.ring = Arc::clone(&new_ring);
        self.finished = false;
        self.stream_started = was_stream_playing;
        self.stream_playing = was_stream_playing;
        let _old_output = std::mem::replace(&mut self.output, new_output);
        if let Ok(mut guard) = self.active_output.write() {
            *guard = ActiveOutputState {
                device: new_device,
                metadata: new_meta.clone(),
                ring: Arc::clone(&new_ring),
            };
        }
        if self.playing {
            let _ = self.produce();
        }
        Ok((new_device, new_meta))
    }

    fn stream_resume(&mut self) -> Result<(), EngineError> {
        if !self.stream_started {
            let producer = self.build_producer(&self.ring, self.device);
            self.output.play(Box::new(producer))?;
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
    active_output: Arc<RwLock<ActiveOutputState>>,
    /// The consumer's control plane. Written directly by the caller rather than
    /// sent as a command, because a gain that must move while audio is in flight
    /// cannot afford a ring-depth of latency.
    volume: Arc<AtomicU32>,
    eq: Arc<EqControl>,
    /// Whether a track is queued to follow the current one, readable without asking
    /// the engine thread (which may be blocked opening a track).
    next_queued: Arc<AtomicBool>,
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
        Self::start_with_profile(runtime, BufferProfile::Standard, open)
    }

    /// Start the engine on an output chosen by `open` with a chosen jitter buffer profile.
    pub fn start_with_profile<F>(
        runtime: Handle,
        profile: BufferProfile,
        open: F,
    ) -> Result<Self, EngineError>
    where
        F: FnOnce() -> Result<Box<dyn AudioOutput>, OutputError> + Send + 'static,
    {
        let (commands, rx) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel();
        let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let eq = Arc::new(EqControl::new());
        let next_queued = Arc::new(AtomicBool::new(false));
        let thread_volume = Arc::clone(&volume);
        let thread_eq = Arc::clone(&eq);
        let thread_next = Arc::clone(&next_queued);
        let target_ms = profile.target_ms();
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
                let metadata = output.metadata();
                let ring = Arc::new(RingBuffer::new(ring_samples(device, target_ms)));
                let active_output = Arc::new(RwLock::new(ActiveOutputState {
                    device,
                    metadata,
                    ring: Arc::clone(&ring),
                }));
                let status = Arc::new(Status::new(target_ms));
                let running = Running {
                    output,
                    device,
                    ring: Arc::clone(&ring),
                    active_output: Arc::clone(&active_output),
                    status: Arc::clone(&status),
                    volume: thread_volume,
                    eq: thread_eq,
                    runtime,
                    pipeline: None,
                    next: None,
                    next_queued: thread_next,
                    pending: Vec::new(),
                    finished: false,
                    playing: false,
                    stream_started: false,
                    stream_playing: false,
                };
                let _ = ready_tx.send(Ok((active_output, Arc::clone(&status))));
                run(rx, running);
            })
            .map_err(|err| EngineError::Spawn(err.to_string()))?;

        let (active_output, status) = ready_rx.recv().map_err(|_| EngineError::Stopped)??;
        Ok(Self {
            commands,
            status,
            active_output,
            volume,
            eq,
            next_queued,
            thread: Some(thread),
        })
    }

    /// Open a track and stop at its start, ready for [`Engine::play`].
    ///
    /// Blocking and fallible: this is where the fetch, the container probe and the
    /// first decode happen, so it is where "this track cannot be played" is
    /// answered — once, to the caller, rather than as a silent state change.
    /// `replay_gain` is the *caller's* decision (which tags, what preamp, whether to
    /// prevent clipping), resolved here into the one multiplier the track plays at;
    /// the resolved value comes back in [`TrackInfo::gain_db`].
    pub fn load(
        &self,
        auth: AuthConfig,
        track: TrackHandle,
        replay_gain: ReplayGainSettings,
    ) -> Result<TrackInfo, EngineError> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::Load {
            auth,
            track,
            replay_gain,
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
    ///
    /// Written straight to the atomic rather than sent as a command, and that is the
    /// whole point of the split: a dragged slider that waited behind a decode pass
    /// and a ring-depth of buffered audio would feel detached from the sound. A
    /// non-finite value means silence rather than a gain of `NaN` propagating into
    /// every sample.
    pub fn set_volume(&self, volume: f32) {
        let volume = if volume.is_nan() {
            0.0
        } else {
            volume.clamp(0.0, 1.0)
        };
        self.volume.store(volume.to_bits(), Ordering::Relaxed);
    }

    /// Set one equaliser band, in dB, clamped to ±12.
    ///
    /// Applied at the consumer for the same reason as volume — an EQ slider is
    /// dragged — and out-of-range band indexes are ignored rather than panicking,
    /// matching [`super::dsp::Eq::set_gain_db`].
    pub fn set_eq_band(&self, band: usize, gain_db: f32) {
        self.eq.set_band(band, gain_db);
    }

    /// Apply a whole equaliser preset at once. A short slice leaves the following
    /// bands where they were; extra values are ignored.
    pub fn set_eq_bands(&self, gains_db: &[f32]) {
        self.eq.set_bands(gains_db);
    }

    /// The equaliser's ten band gains as last set.
    pub fn eq_bands(&self) -> [f32; EQ_BANDS_HZ.len()] {
        self.eq.bands()
    }

    /// Say what plays when the current track runs out, and how the two should join.
    ///
    /// This is the whole of the gapless protocol, and it is deliberately this small:
    /// the **controller** decides what is next *and* how the two should join (it holds
    /// the queue, the gapless rule and the listener's preferences — none of which the
    /// engine can see) and says so here; the **chain** decides the mechanics. The
    /// `transition` is that decision, and `crossfade_seconds` is the length it applies
    /// to — ignored unless the transition is a crossfade, and clamped either way.
    ///
    /// What the chain does with each answer:
    ///
    /// - **Gapless** — the next track's samples continue through this track's very
    ///   filter, which is what makes the seam bit-identical to one continuous stream.
    ///   The join happens at exhaustion, and the decision is free: the same resampler
    ///   and the same channel mapper stay in place, so nothing is rebuilt and nothing
    ///   is pre-decoded.
    /// - **Crossfade** — the incoming track gets its own decoder, gain, filter and
    ///   mapper, because one resampler processes one stream, and the two are mixed at
    ///   the device's rate with an equal-power envelope. The fade starts before this
    ///   track ends, which is the whole difference between a fade and a cut, and it
    ///   starts from the length the container declares — a track with **no declared
    ///   length cannot be faded** (there is no moment to start, which is the same
    ///   reason the gapless rule refuses to fade a stream) and joins seamlessly
    ///   instead.
    /// - **Hard cut** — refused with [`EngineError::NotASeam`]: a hard cut is not a
    ///   seam but a *load* while something is playing, so it is not something a queue
    ///   can express.
    ///
    /// Queuing a second track replaces the first, `load` and `stop` clear it, and a
    /// seek does not — seeking within a track does not change what follows it. When
    /// the join happens the queued track is consumed,
    /// [`Engine::track_generation`] moves and [`Engine::has_next`] becomes false,
    /// which is the caller's signal to queue whatever comes after *that*.
    ///
    /// Blocking and fallible for the same reason as [`Engine::load`]: the fetch and
    /// the container probe are where "this track cannot be played" is answered, and
    /// answering it while there is still a track to play is the only place the answer
    /// is not a broken seam.
    pub fn queue_next(
        &self,
        auth: AuthConfig,
        track: TrackHandle,
        replay_gain: ReplayGainSettings,
        transition: Transition,
        crossfade_seconds: f32,
    ) -> Result<TrackInfo, EngineError> {
        let (reply, answer) = mpsc::channel();
        self.send(Command::QueueNext {
            auth,
            track,
            replay_gain,
            transition,
            crossfade_seconds,
            reply,
        })?;
        answer.recv().map_err(|_| EngineError::Stopped)?
    }

    /// Drop a queued next track, for a decision the controller changed its mind
    /// about (a skip, gapless turned off).
    ///
    /// The flag is cleared here *as well as* on the engine thread, because the
    /// command has to travel: leaving it set until the thread got to it would make
    /// `has_next` answer a question about a track the caller has just cancelled.
    pub fn clear_next(&self) {
        self.next_queued.store(false, Ordering::Relaxed);
        self.send_quiet(Command::ClearNext);
    }

    /// Whether a track is queued to follow the current one.
    ///
    /// An atomic rather than a command, so it answers even while the engine thread is
    /// blocked opening a track.
    pub fn has_next(&self) -> bool {
        self.next_queued.load(Ordering::Relaxed)
    }

    /// How many tracks have *started* in this stream.
    ///
    /// The only way to see a gapless seam from outside: the state stays `Playing`,
    /// the position restarts and the duration changes, and this counter moves. The
    /// caller compares it against the number of tracks it asked for and knows which
    /// one is playing without a separate event.
    ///
    /// It moves when the seam is *produced*, which is up to one ring-depth (750 ms)
    /// before it is heard. Ticket 55 is the audible-clock refinement.
    pub fn track_generation(&self) -> u64 {
        self.status.track_generation.load(Ordering::Relaxed)
    }

    /// Unload the current track and go back to [`EngineState::Idle`].
    ///
    /// The queued-next flag is cleared here as well as on the engine thread, for the
    /// same reason [`Engine::clear_next`] clears it: a stop means there is nothing
    /// left to follow, and `has_next` must not keep saying otherwise until the
    /// command lands.
    pub fn stop(&self) {
        self.next_queued.store(false, Ordering::Relaxed);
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

    /// Update the jitter buffer profile used by idle/next output streams.
    pub fn set_buffer_profile(&self, profile: BufferProfile) {
        self.status
            .buffer_target_ms
            .store(profile.target_ms(), Ordering::Relaxed);
        self.send_quiet(Command::SetBufferProfile(profile));
    }

    /// Live buffer health snapshot computed without blocking the audio callback.
    pub fn buffer_health(&self) -> BufferHealth {
        let guard = self
            .active_output
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let channels = guard.device.channels.max(1);
        let ring_capacity_frames = guard.ring.capacity() / channels;
        let ring_available_frames = guard.ring.available() / channels;
        let ring_occupancy_pct = ring_available_frames
            .saturating_mul(100)
            .checked_div(ring_capacity_frames)
            .unwrap_or(0)
            .min(100) as u8;
        let target_ms = self.status.buffer_target_ms.load(Ordering::Relaxed);
        BufferHealth {
            buffer_profile: BufferProfile::from_target_ms(target_ms),
            buffer_target_ms: target_ms,
            ring_capacity_frames,
            ring_available_frames,
            ring_occupancy_pct,
            underruns: self.underruns(),
            stream_errors: self.status.stream_errors.load(Ordering::Relaxed),
        }
    }

    /// Switch the live output stream to the device returned by `open` without
    /// dropping the current decode pipeline. Rolls back cleanly on failure.
    pub fn switch_output_with<F>(
        &self,
        open: F,
    ) -> Result<(DeviceConfig, OutputDeviceMetadata), EngineError>
    where
        F: FnOnce() -> Result<Box<dyn AudioOutput>, OutputError> + Send + 'static,
    {
        let (reply, answer) = mpsc::channel();
        self.send(Command::SwitchOutput {
            open: Box::new(open),
            reply,
        })?;
        answer.recv().map_err(|_| EngineError::Stopped)?
    }

    /// The device this engine is currently running on.
    pub fn device_config(&self) -> DeviceConfig {
        let guard = self
            .active_output
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.device
    }

    /// Detailed identity and capability metadata for the active output device.
    pub fn device_metadata(&self) -> OutputDeviceMetadata {
        let guard = self
            .active_output
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.metadata.clone()
    }

    /// The buffer the device reads from — the same `Arc` the callback holds.
    ///
    /// Exposed for diagnostics and for tests that need to act as the device; it is
    /// the ring itself, not a copy, so draining it is exactly what a callback does.
    pub fn ring(&self) -> Arc<RingBuffer> {
        let guard = self
            .active_output
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        Arc::clone(&guard.ring)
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
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::audio::dsp::gain_to_linear;
    use crate::audio::source::MemoryFetcher;
    use crate::test_helpers::http_mocks::{DownloadBehavior, DownloadServer};
    use crate::test_helpers::shared::{audio_test_runtime, test_auth};
    use crate::track::TrackHandle;
    use std::io::Cursor;
    use std::time::Instant;

    /// A track to play. The engine takes a track, not a URL — the URL is the
    /// webview's credential-free handle, and the shell turns it into one of
    /// these.
    fn track(id: &str) -> TrackHandle {
        TrackHandle::new(id, 0, false).expect("a track handle")
    }

    /// The same fixture the other modules use, so a number measured here means the
    /// same thing as there: 44.1 kHz, mono, 11025 frames, 440 Hz at half scale.
    pub(crate) fn fixture_bytes(name: &str) -> Vec<u8> {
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
        pipeline_with_gain(device, ReplayGainSettings::NONE)
    }

    fn pipeline_with_gain(device: DeviceConfig, replay_gain: ReplayGainSettings) -> Pipeline {
        Pipeline::open(
            MemoryFetcher::new(fixture_bytes("tone.wav")),
            device,
            replay_gain,
        )
        .unwrap()
    }

    /// Drain every chunk a pipeline will produce, end included.
    fn drain(pipeline: &mut Pipeline) -> Vec<f32> {
        let mut out = Vec::new();
        let mut passes = 0;
        while pipeline.next_chunk(&mut out).unwrap() == Chunk::More {
            passes += 1;
            assert!(passes < 10_000, "the pipeline never reported the end");
        }
        pipeline.finish(&mut out).unwrap();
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

    /// A producer over a ring, wired to a control plane the test also holds — the
    /// same shape the engine thread builds, minus the device.
    fn producer(
        device: DeviceConfig,
        ring: &Arc<RingBuffer>,
        status: &Arc<Status>,
        volume: &Arc<AtomicU32>,
        eq: &Arc<EqControl>,
    ) -> EngineProducer {
        EngineProducer {
            ring: Arc::clone(ring),
            status: Arc::clone(status),
            volume: Arc::clone(volume),
            eq: Eq::new(device.sample_rate as f32, device.channels.max(1)),
            eq_control: Arc::clone(eq),
            eq_reset_seen: eq.resets.load(Ordering::Relaxed),
        }
    }

    #[test]
    fn the_producer_applies_volume_and_counts_a_short_read() {
        let ring = Arc::new(RingBuffer::new(64));
        let status = Arc::new(Status::new(RING_TARGET_MS));
        let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let eq = Arc::new(EqControl::new());
        let device = DeviceConfig {
            sample_rate: 44_100,
            channels: 1,
        };
        let mut producer = producer(device, &ring, &status, &volume, &eq);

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

    /// One second of a 1 kHz sine, interleaved at `channels`, as the ring would
    /// hold it.
    fn sine(rate: u32, channels: usize, seconds: f32) -> Vec<f32> {
        let frames = (rate as f32 * seconds) as usize;
        let mut samples = Vec::with_capacity(frames * channels);
        for frame in 0..frames {
            let value = (2.0 * std::f32::consts::PI * 1_000.0 * frame as f32 / rate as f32).sin();
            for _ in 0..channels {
                samples.push(value);
            }
        }
        samples
    }

    #[test]
    fn a_flat_equaliser_is_not_applied_at_all() {
        // The pass-through guarantee: an EQ at every band 0 dB must not be ten
        // transparent filters, it must be no filters. Bit-identical, not "close".
        let device = DeviceConfig {
            sample_rate: 44_100,
            channels: 2,
        };
        let input = sine(device.sample_rate, device.channels, 0.25);
        let ring = Arc::new(RingBuffer::new(input.len()));
        let status = Arc::new(Status::new(RING_TARGET_MS));
        let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let eq = Arc::new(EqControl::new());
        let mut producer = producer(device, &ring, &status, &volume, &eq);
        ring.write(&input);

        let mut out = vec![0.0f32; input.len()];
        assert_eq!(producer.fill(&mut out), input.len());
        assert_eq!(out, input, "a flat EQ changed the samples");
    }

    #[test]
    fn a_band_set_through_the_control_plane_is_heard_on_the_next_period() {
        // The claim behind applying the EQ at the consumer at all: a slider move
        // reaches the audio thread at the next callback, with no re-decode and
        // nothing waiting behind the ring. Measured as energy, not as coefficient
        // equality — the filter is what runs.
        let device = DeviceConfig {
            sample_rate: 48_000,
            channels: 2,
        };
        let input = sine(device.sample_rate, device.channels, 1.0);
        let ring = Arc::new(RingBuffer::new(input.len()));
        let status = Arc::new(Status::new(RING_TARGET_MS));
        let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let eq = Arc::new(EqControl::new());
        let mut producer = producer(device, &ring, &status, &volume, &eq);

        // The 1 kHz band, +12 dB, written by whoever holds the engine handle.
        eq.set_band(5, 12.0);
        ring.write(&input);
        let mut out = vec![0.0f32; input.len()];
        assert_eq!(producer.fill(&mut out), input.len());

        // Measured over the second half, so the filter's start-up transient has
        // settled — the same measurement dsp.rs makes of the filter alone.
        let settle = out.len() / 2;
        let rms = |samples: &[f32]| {
            let sum: f64 = samples[settle..]
                .iter()
                .map(|s| f64::from(*s) * f64::from(*s))
                .sum();
            (sum / (samples.len() - settle) as f64).sqrt() as f32
        };
        let gain_db = 20.0 * (rms(&out) / rms(&input)).log10();
        assert!(
            (gain_db - 12.0).abs() < 0.5,
            "a +12 dB band moved a 1 kHz sine by {gain_db:.2} dB at the device"
        );

        // Back to flat: the same control plane, the other direction — and the
        // coefficients must actually be rebuilt back to pass-through.
        eq.set_bands(&[0.0; EQ_BANDS_HZ.len()]);
        ring.write(&input);
        let mut flat = vec![0.0f32; input.len()];
        assert_eq!(producer.fill(&mut flat), input.len());
        assert_eq!(flat, input, "the EQ did not go back to flat");
    }

    #[test]
    fn a_reset_stops_the_filters_ringing_over_the_new_position() {
        // A seek does not just move the decoder: the biquads are still ringing from
        // audio the listener will never hear again. Feeding them silence is how the
        // ringing is made visible — with a reset the tail is exactly zero.
        let device = DeviceConfig {
            sample_rate: 48_000,
            channels: 1,
        };
        let ring = Arc::new(RingBuffer::new(8_192));
        let status = Arc::new(Status::new(RING_TARGET_MS));
        let volume = Arc::new(AtomicU32::new(1.0f32.to_bits()));
        let eq = Arc::new(EqControl::new());
        eq.set_band(5, 12.0);
        let mut producer = producer(device, &ring, &status, &volume, &eq);

        // A burst of tone, then nothing — exactly what a seek into silence looks like
        // to a filter that was not told about it.
        ring.write(&sine(device.sample_rate, 1, 0.05));
        let mut out = vec![0.0f32; 2_400];
        assert_eq!(producer.fill(&mut out), 2_400);
        assert!(peak(&out) > 0.5, "the burst should have been loud");

        ring.write(&vec![0.0f32; 512]);
        let mut ringing = vec![0.0f32; 512];
        assert_eq!(producer.fill(&mut ringing), 512);
        assert!(
            peak(&ringing) > 1e-4,
            "an unreset filter should still be ringing, measured {}",
            peak(&ringing)
        );

        // Now the same thing with the engine's seek path having asked for a reset.
        eq.request_reset();
        ring.write(&vec![0.0f32; 512]);
        let mut reset = vec![0.0f32; 512];
        assert_eq!(producer.fill(&mut reset), 512);
        assert_eq!(
            peak(&reset),
            0.0,
            "a reset filter must output absolute silence, measured {}",
            peak(&reset)
        );
    }

    #[test]
    fn equaliser_controls_clamp_and_ignore_out_of_range_bands() {
        // The rules are the DSP module's, and the control plane is where a UI's
        // value arrives — so this is where they have to hold. A preset that can
        // round-trip through JSON and a slider that can be dragged past its end are
        // both reachable, and neither may reach a filter.
        let (engine, _ring) = start_fake(48_000, 2);
        engine.set_eq_band(5, 40.0);
        engine.set_eq_band(5, f32::NAN);
        assert_eq!(engine.eq_bands()[5], 0.0, "NaN must resolve to flat");
        engine.set_eq_band(5, 40.0);
        assert_eq!(engine.eq_bands()[5], 12.0, "a band must clamp to +12 dB");
        engine.set_eq_band(5, -400.0);
        assert_eq!(engine.eq_bands()[5], -12.0, "a band must clamp to -12 dB");

        // Out of range is ignored, not wrapped onto band 0 — asserted after the preset,
        // so a wrap onto band 0 would be visible.
        engine.set_eq_bands(&[1.0, 2.0]);
        engine.set_eq_band(99, 6.0);
        assert_eq!(
            engine.eq_bands(),
            [1.0, 2.0, 0.0, 0.0, 0.0, -12.0, 0.0, 0.0, 0.0, 0.0],
            "an out-of-range band must be ignored, not wrapped onto band 0"
        );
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
    // The track's own gain, applied in the pipeline
    // ------------------------------------------------------------------

    #[test]
    fn a_track_gain_scales_every_sample_by_exactly_the_multiplier_it_reports() {
        // ReplayGain is one number for a whole track, so the claim is arithmetic:
        // every sample comes out at exactly `sample × gain`, and the multiplier can
        // be read back in dB. A device that matches the file makes the comparison
        // exact rather than approximate.
        let gain_db = 20.0 * 0.5f32.log10(); // −6.0206 dB, i.e. half
        let settings = ReplayGainSettings {
            gain_db,
            ..ReplayGainSettings::NONE
        };
        let mut pipeline = pipeline_with_gain(
            DeviceConfig {
                sample_rate: 44_100,
                channels: 1,
            },
            settings,
        );
        assert!(
            (pipeline.track_gain_db() - gain_db).abs() < 1e-4,
            "reported {} dB",
            pipeline.track_gain_db()
        );

        let samples = drain(&mut pipeline);
        let reference = reference_samples("tone.wav");
        assert_eq!(samples.len(), reference.len());
        let gain = gain_to_linear(gain_db);
        for (got, want) in samples.iter().zip(reference.iter()) {
            assert_eq!(*got, want * gain);
        }
        assert!(
            peak(&samples) > 0.24 && peak(&samples) < 0.26,
            "half of 0.5"
        );
    }

    #[test]
    fn clip_prevention_pulls_the_gain_back_to_what_the_peak_allows() {
        // The ReplayGain 1.0 rule — `peak × gain ≤ 1.0` — has to hold on the samples,
        // not in the settings type: a track tagged +12 dB whose peak is already 0.5
        // may only be multiplied by two, and that is measured through the whole
        // chain. Without it the same tag overshoots full scale, which is the loud
        // passage that would clip at the device.
        let device = DeviceConfig {
            sample_rate: 44_100,
            channels: 1,
        };
        let asked = ReplayGainSettings {
            gain_db: 12.0,
            peak: Some(0.5),
            ..ReplayGainSettings::NONE
        };
        let prevented = ReplayGainSettings {
            prevent_clip: true,
            ..asked
        };

        let loud = drain(&mut pipeline_with_gain(device, asked));
        let safe = drain(&mut pipeline_with_gain(device, prevented));

        let ceiling = gain_to_linear(12.0).min(1.0 / 0.5);
        let expected = peak(&loud) / gain_to_linear(12.0) * ceiling;
        assert!(
            (peak(&safe) - expected).abs() < 1e-3,
            "prevented peak {} vs expected {expected}",
            peak(&safe)
        );
        assert!(
            peak(&safe) <= 1.0,
            "clip prevention left the peak at {}",
            peak(&safe)
        );
        assert!(
            peak(&loud) > 1.0,
            "without prevention a +12 dB tag should overshoot, measured {}",
            peak(&loud)
        );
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

    /// `start_fake` for the eval harness (`crate::eval`), which measures a stream
    /// start on the same device-free engine every other test here uses.
    pub(crate) fn eval_fake_engine() -> (Engine, Arc<RingBuffer>) {
        start_fake(48_000, 2)
    }

    /// An `AudioOutput` that hands its producer back to the test.
    ///
    /// `NullOutput` can only prove the engine produced the right samples; it cannot
    /// prove the *gains* the engine set reach the audio thread, because it drops the
    /// one object that reads them. This one gives it to the test, which then acts as
    /// the device.
    struct RecordingOutput {
        config: DeviceConfig,
        producers: Sender<Box<dyn SampleProducer>>,
    }

    impl AudioOutput for RecordingOutput {
        fn config(&self) -> DeviceConfig {
            self.config
        }

        fn play(&mut self, producer: Box<dyn SampleProducer>) -> Result<(), OutputError> {
            let _ = self.producers.send(producer);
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
        let info = engine
            .load(auth, track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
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
        engine
            .load(auth, track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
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
    fn the_gains_the_engine_sets_reach_the_device() {
        // The control plane's whole justification is that a dragged control is heard
        // without waiting for the ring, so the wiring has to be proved end to end:
        // the producer the *engine* hands to the device is the one that reads the
        // engine's own volume and EQ.
        let (producers, handoff) = mpsc::channel();
        let config = DeviceConfig {
            sample_rate: 48_000,
            channels: 2,
        };
        let engine = Engine::start_with(audio_test_runtime(), move || {
            Ok(Box::new(RecordingOutput { config, producers }))
        })
        .unwrap();
        let ring = engine.ring();

        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes("tone.wav"),
            ..Default::default()
        });
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        engine
            .load(auth, track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
        engine.play();

        let mut device = handoff
            .recv_timeout(Duration::from_secs(5))
            .expect("the engine must hand its producer to the device");

        // Unity volume, flat EQ: the device hears the ring's own level, which for the
        // 0.5-amplitude fixture is 0.5 — the mono track duplicated at unity and
        // resampled, with no gain stage touching it.
        wait_until(Duration::from_secs(5), || ring.available() >= 16_000);
        let mut out = vec![0.0f32; 4_096];
        assert_eq!(device.fill(&mut out), out.len());
        let natural = peak(&out);
        assert!(
            (natural - 0.5).abs() < 0.02,
            "the untouched track measured {natural}"
        );

        // Volume written straight from the caller's thread, heard on the next period.
        engine.set_volume(0.5);
        wait_until(Duration::from_secs(5), || ring.available() >= 4_096);
        let mut out = vec![0.0f32; 4_096];
        assert_eq!(device.fill(&mut out), out.len());
        let half = peak(&out);
        assert!(
            (half - 0.25).abs() < 0.02,
            "half volume should measure half the level, measured {half}"
        );

        // And the equaliser, written the same way: +12 dB in the 500 Hz octave lifts a
        // 440 Hz tone even though it is not exactly at the band's centre.
        engine.set_eq_band(4, 12.0);
        wait_until(Duration::from_secs(5), || ring.available() >= 4_096);
        let mut out = vec![0.0f32; 4_096];
        assert_eq!(device.fill(&mut out), out.len());
        let boosted = peak(&out);
        assert!(
            boosted > half * 1.2,
            "a +12 dB octave at 500 Hz left a 440 Hz tone at {boosted} (from {half})"
        );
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
    fn a_server_error_document_fails_the_load_as_a_fetch_error_not_a_format_one() {
        // The case measured on the phone (ticket 59 phase 2, ticket 60): the server
        // answered `200` with its own error document, those bytes went to the
        // decoder, and the caller was told the *format* was unsupported while the
        // file was simply missing.
        let server = DownloadServer::start(DownloadBehavior {
            body: br#"{"subsonic-response":{"status":"failed","version":"1.16.1","type":"navidrome","openSubsonic":true,"error":{"code":0,"message":"Internal Server Error: open /music/_smoketest/test_song.flac: no such file or directory"}}}"#.to_vec(),
            honor_range: false,
            content_type: Some("application/json".to_string()),
            ..Default::default()
        });
        let (engine, _ring) = start_fake(48_000, 2);
        let mut auth = test_auth();
        auth.server_url = server.base_url();

        let err = match engine.load(auth, track("tr-1"), ReplayGainSettings::NONE) {
            Ok(_) => panic!("a server error document must not load as a track"),
            Err(err) => err,
        };
        match &err {
            EngineError::Source(SourceError::Server { status, message }) => {
                assert_eq!(*status, 200);
                assert!(
                    message.contains("no such file or directory"),
                    "the server's own words belong in the error: {message}"
                );
            }
            other => panic!("a server error document is a fetch error, got {other:?}"),
        }
        // The distinction that matters: the sentence a genuinely unsupported codec
        // produces must not appear, because no codec was consulted.
        let text = err.to_string();
        assert!(
            !text.contains("format"),
            "the error must not blame a codec: {text}"
        );
        assert_eq!(engine.state(), EngineState::Failed);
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
        let info = engine
            .load(auth, track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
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

    #[test]
    #[ignore = "needs a working output device; run with --ignored to hear two tracks joined"]
    fn plays_two_tracks_gaplessly_to_the_real_device() {
        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes("tone.wav"),
            ..Default::default()
        });
        let engine = Engine::start(audio_test_runtime()).unwrap();
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        engine
            .load(auth.clone(), track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
        engine
            .queue_next(
                auth,
                track("tr-2"),
                ReplayGainSettings::NONE,
                Transition::Gapless,
                0.0,
            )
            .unwrap();

        engine.play();
        wait_until(Duration::from_secs(10), || {
            engine.state() == EngineState::Ended
        });

        // Half a second of audio came out of one stream: the seam happened (the
        // generation moved) and the *second* track played to its end — the position
        // is the new track's, not a continuation of the old one's.
        assert_eq!(engine.track_generation(), 2, "the seam did not happen");
        assert_eq!(
            engine.position_seconds(),
            0.25,
            "the second track did not play out"
        );
        eprintln!(
            "MEASURE gapless device={} underruns={}",
            engine.device_config(),
            engine.underruns()
        );
    }

    // ------------------------------------------------------------------
    // The gapless seam
    // ------------------------------------------------------------------

    /// A 16-bit mono PCM WAV around `samples` at `rate`.
    ///
    /// Exists for one test — a seam across two *different* rates — which cannot be
    /// made from the committed fixtures because they are all 44.1 kHz. The samples
    /// come from a fixture, so nothing third-party is introduced.
    fn wav_bytes(samples: &[f32], rate: u32) -> Vec<u8> {
        let data_len = (samples.len() * 2) as u32;
        let mut wav = Vec::with_capacity(44 + data_len as usize);
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data_len).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
        wav.extend_from_slice(&1u16.to_le_bytes()); // mono
        wav.extend_from_slice(&rate.to_le_bytes());
        wav.extend_from_slice(&(rate * 2).to_le_bytes()); // bytes per second
        wav.extend_from_slice(&2u16.to_le_bytes()); // bytes per frame
        wav.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&data_len.to_le_bytes());
        for sample in samples {
            wav.extend_from_slice(&((sample * 32768.0).round() as i16).to_le_bytes());
        }
        wav
    }

    /// `frames` of a sine at `frequency` and half scale, as a mono WAV.
    ///
    /// A crossfade needs two *distinguishable* tracks long enough to fade inside — the
    /// shortest fade is a second — and a device rate where the resampler is a no-op,
    /// so the only arithmetic left in the output is the envelope itself.
    fn tone_wav(frequency: f32, frames: usize, rate: u32) -> Vec<u8> {
        let samples: Vec<f32> = (0..frames)
            .map(|i| 0.5 * (std::f32::consts::TAU * frequency * i as f32 / rate as f32).sin())
            .collect();
        wav_bytes(&samples, rate)
    }

    /// A WAV's samples decoded with nothing in between.
    ///
    /// Used as a reference: a track at the device's own rate and channel count needs no
    /// conversion, so what the chain hands out for it is exactly this.
    fn decoded(bytes: &[u8]) -> Vec<f32> {
        let mut decoder = TrackDecoder::open(Box::new(Cursor::new(bytes.to_vec())), None).unwrap();
        let mut buf = vec![0.0f32; 1024];
        let mut out = Vec::new();
        loop {
            let frames = decoder.decode_into(&mut buf).unwrap();
            if frames == 0 {
                break;
            }
            out.extend_from_slice(&buf[..frames]);
        }
        out
    }

    #[test]
    fn a_queued_track_joins_the_stream_with_no_seam_at_all() {
        // The claim in one comparison. The fixture is 11025 frames of 440 Hz — exactly
        // 110 cycles — so the file played twice is a *continuous* sine of 22050 frames,
        // and a 48 kHz device forces the resampler to be real work rather than a
        // relabel. So: resample both copies as one stream (the reference), then
        // resample the same two copies through a seam (the claim). A seam that flushed
        // and restarted the filter would zero-pad A's tail and hand B to a cold
        // filter, and the two would not be equal.
        let device = DeviceConfig {
            sample_rate: 48_000,
            channels: 1,
        };
        let one = reference_samples("tone.wav");
        let mut two = one.clone();
        two.extend_from_slice(&one);

        let mut converter = Resampler::new(44_100, 48_000, 1).unwrap();
        let mut reference = converter.process(&two).unwrap();
        // Flushed, because the chained path ends with a real end of stream: the two
        // must agree on the whole stream, tail included.
        reference.extend(converter.flush().unwrap());
        assert!(
            reference.len() > 23_000,
            "the reference is not a resampled half-second, so comparing against it \
             would prove nothing: {} frames",
            reference.len()
        );

        let mut chain = pipeline(device);
        let mut next = Some(pipeline(device));
        let mut out = Vec::new();
        loop {
            match chain.next_chunk(&mut out).unwrap() {
                Chunk::More => {}
                Chunk::Exhausted => match next.take() {
                    Some(following) => chain.adopt(following, &mut out).unwrap(),
                    None => {
                        chain.finish(&mut out).unwrap();
                        break;
                    }
                },
                Chunk::Ended => break,
            }
        }

        // Not "close": the same samples. The seam is the same stream, so the chunk
        // boundaries the two paths feed the converter are the only difference — and
        // the converter consumes whole blocks, so even those do not reach the output.
        assert_eq!(
            out.len(),
            reference.len(),
            "a seamless seam cannot change the length of the stream"
        );
        assert_eq!(out, reference, "the seam is not a continuum");
    }

    #[test]
    fn a_seam_across_two_rates_keeps_both_tracks_exactly() {
        // The formats disagree, so one converter cannot carry both: the old one is
        // flushed — its tail zero-padded, the honest price of a rate change mid-album
        // — and a new one built for what follows. What must not happen is losing
        // either track or inserting a hole, and both are checked exactly rather than
        // approximately: A comes out exactly as a standalone flush would produce it,
        // and B comes out verbatim, because a 48 kHz track on a 48 kHz device needs no
        // conversion at all.
        let device = DeviceConfig {
            sample_rate: 48_000,
            channels: 1,
        };
        let one = reference_samples("tone.wav");
        let same_audio_at_48k = wav_bytes(&one, 48_000);

        let mut chain = pipeline(device);
        let following = Pipeline::open(
            MemoryFetcher::new(same_audio_at_48k.clone()),
            device,
            ReplayGainSettings::NONE,
        )
        .unwrap();

        let mut out = Vec::new();
        while chain.next_chunk(&mut out).unwrap() == Chunk::More {}
        chain.adopt(following, &mut out).unwrap();
        while chain.next_chunk(&mut out).unwrap() == Chunk::More {}
        chain.finish(&mut out).unwrap();

        let mut standalone = Resampler::new(44_100, 48_000, 1).unwrap();
        let mut expected_a = standalone.process(&one).unwrap();
        expected_a.extend(standalone.flush().unwrap());
        // 12001, not 12000: `11025 × 48000/44100` is 12000.000000000001 in f64 and the
        // flush ceils the frames it owes, so this fixture's honest length at 48 kHz is
        // "12000 ± 1 frame" — which is what c1's whole-track test already says, and why
        // nothing asserts an exact 12000.
        assert_eq!(expected_a.len(), 12_001, "0.25 s at 44.1 kHz, at 48 kHz");

        // B's own samples, decoded independently, so the comparison does not depend on
        // anything the chain did.
        let expected_b = decoded(&same_audio_at_48k);

        assert_eq!(
            out.len(),
            expected_a.len() + expected_b.len(),
            "the seam lost or invented audio"
        );
        assert_eq!(
            &out[..expected_a.len()],
            &expected_a[..],
            "A was not flushed"
        );
        assert_eq!(
            &out[expected_a.len()..],
            &expected_b[..],
            "B was not verbatim"
        );
    }

    #[test]
    fn a_seam_keeps_playing_and_moves_the_generation() {
        // The seam is a track change nobody asked for, so it is invisible in the state
        // machine — `Playing` before and after — and visible only in the generation,
        // the duration and the position. This runs against a device that never
        // consumes a sample, where both 0.25 s tracks fit in the ring, so the seam is
        // reached as soon as the decoder is exhausted.
        let (engine, ring) = start_fake(48_000, 2);
        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes("tone.wav"),
            ..Default::default()
        });
        let mut auth = test_auth();
        auth.server_url = server.base_url();

        assert_eq!(engine.track_generation(), 0);
        engine
            .load(auth.clone(), track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
        assert_eq!(engine.track_generation(), 1, "a load starts a track");
        assert!(!engine.has_next());

        let queued = engine
            .queue_next(
                auth,
                track("tr-2"),
                ReplayGainSettings::NONE,
                Transition::Gapless,
                0.0,
            )
            .unwrap();
        assert_eq!(queued.duration_seconds, Some(0.25));
        assert!(engine.has_next());
        assert_eq!(
            engine.state(),
            EngineState::Ready,
            "queuing a track must not start playing it"
        );

        engine.play();
        wait_until(Duration::from_secs(5), || engine.track_generation() == 2);

        assert_eq!(
            engine.state(),
            EngineState::Playing,
            "a seam is not an ending"
        );
        assert!(!engine.has_next(), "the queued track was consumed");
        assert!(ring.available() > 0, "the seam produced no audio");
        assert!(
            engine.position_seconds() < 0.1,
            "the position must restart for the new track, measured {}",
            engine.position_seconds()
        );
    }

    #[test]
    fn a_queued_next_track_is_cleared_by_load_stop_and_clear() {
        // The queue is one slot, and every way of changing what plays has to leave it
        // consistent: a skip makes the queued track the wrong next track, a stop makes
        // it meaningless, and the caller can change its mind.
        let (engine, _ring) = start_fake(48_000, 2);
        let server = DownloadServer::start(DownloadBehavior {
            body: fixture_bytes("tone.wav"),
            ..Default::default()
        });
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        let queue = |engine: &Engine, auth: AuthConfig, track: TrackHandle| {
            engine.queue_next(
                auth,
                track,
                ReplayGainSettings::NONE,
                Transition::Gapless,
                0.0,
            )
        };

        assert!(
            matches!(
                queue(&engine, auth.clone(), track("tr-1")),
                Err(EngineError::NoCurrentTrack)
            ),
            "a next track with nothing to follow is a caller error, not a silent no-op"
        );

        engine
            .load(auth.clone(), track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
        assert!(
            matches!(
                engine.queue_next(
                    auth.clone(),
                    track("tr-2"),
                    ReplayGainSettings::NONE,
                    Transition::HardCut,
                    0.0
                ),
                Err(EngineError::NotASeam)
            ),
            "a hard cut is a load, not a seam, and saying so beats guessing"
        );
        queue(&engine, auth.clone(), track("tr-2")).unwrap();
        assert!(engine.has_next());
        engine.clear_next();
        assert!(!engine.has_next(), "clear_next must clear");

        queue(&engine, auth.clone(), track("tr-3")).unwrap();
        engine
            .load(auth.clone(), track("tr-9"), ReplayGainSettings::NONE)
            .unwrap();
        assert!(
            !engine.has_next(),
            "a skip invalidates the queued next track"
        );

        queue(&engine, auth, track("tr-4")).unwrap();
        engine.stop();
        assert!(!engine.has_next(), "a stop leaves nothing to follow");
    }

    // ------------------------------------------------------------------
    // The crossfade
    // ------------------------------------------------------------------

    #[test]
    fn a_crossfade_is_equal_power_and_cuts_the_outgoing_tail() {
        // 48 kHz on a 48 kHz device, so both tracks are passthrough and the only
        // arithmetic left in the output is the envelope — which is then compared
        // against the envelope worked out from scratch, not against itself.
        let rate = 48_000usize;
        let device = DeviceConfig {
            sample_rate: rate as u32,
            channels: 1,
        };
        let fade_frames = rate; // one second: the shortest fade there is
        let total = rate * 3 / 2; // 1.5 s, so the fade fits with room after it

        let outgoing_bytes = tone_wav(440.0, total, rate as u32);
        let incoming_bytes = tone_wav(660.0, total, rate as u32);
        let outgoing = decoded(&outgoing_bytes);
        let incoming = decoded(&incoming_bytes);

        let mut chain = Pipeline::open(
            MemoryFetcher::new(outgoing_bytes),
            device,
            ReplayGainSettings::NONE,
        )
        .unwrap();
        let following = Pipeline::open(
            MemoryFetcher::new(incoming_bytes),
            device,
            ReplayGainSettings::NONE,
        )
        .unwrap();
        assert_eq!(chain.begin_crossfade(following, 1.0).unwrap(), 1.0);
        assert!(chain.is_crossfading());

        let mut out = Vec::new();
        while chain.next_chunk(&mut out).unwrap() == Chunk::More {}
        chain.finish(&mut out).unwrap();

        // The fade lasts exactly its own length and then the incoming track plays on,
        // so the outgoing track's last half-second is *gone*. That absence is the
        // crossfade: the total would be `2 × total` if the tail were kept.
        assert_eq!(
            out.len(),
            total,
            "the fade replaces the outgoing tail rather than being added before it"
        );

        // Equal power, at points spread across the fade, computed here rather than
        // read back from the envelope object.
        for frame in [0usize, 1, 12_000, fade_frames / 2, 36_000, fade_frames - 1] {
            let angle = (frame as f32 / fade_frames as f32) * std::f32::consts::FRAC_PI_2;
            let expected = outgoing[frame] * angle.cos() + incoming[frame] * angle.sin();
            assert!(
                (out[frame] - expected).abs() < 1e-6,
                "frame {frame}: mixed {} but equal power says {expected}",
                out[frame]
            );
        }

        // After the envelope is spent the incoming track is at full level, sample for
        // sample — so the fade hands over rather than leaving a level offset behind.
        // Reported as the first offending frame: comparing two 24 000-sample slices
        // with `assert_eq!` prints a wall of numbers that says nothing.
        if let Some(offset) = out[fade_frames..]
            .iter()
            .zip(&incoming[fade_frames..])
            .position(|(a, b)| a != b)
        {
            let at = fade_frames + offset;
            panic!(
                "the handover is not clean: frame {at} is {} but the incoming track \
                 has {} (out has {} samples, the incoming track {})",
                out[at],
                incoming[at],
                out.len(),
                incoming.len(),
            );
        }
    }

    #[test]
    fn a_crossfade_starts_before_the_track_ends_and_is_reported_when_the_fade_is_over() {
        // The whole point of a fade is that it begins *before* a track ends, so this
        // needs tracks long enough to fade inside and a device that actually consumes
        // — otherwise the producer stalls against a full ring long before the end is
        // in sight. One second of audio fewer than the two tracks came out, and that
        // second is the crossfade's signature: the first track's tail is replaced, not
        // appended.
        let rate = 48_000usize;
        let frames = rate * 2;
        let server = DownloadServer::start(DownloadBehavior {
            body: tone_wav(440.0, frames, rate as u32),
            ..Default::default()
        });
        let (engine, ring) = start_fake(rate as u32, 1);
        let mut auth = test_auth();
        auth.server_url = server.base_url();

        let first = engine
            .load(auth.clone(), track("tr-1"), ReplayGainSettings::NONE)
            .unwrap();
        assert_eq!(first.duration_seconds, Some(2.0));
        engine
            .queue_next(
                auth,
                track("tr-2"),
                ReplayGainSettings::NONE,
                Transition::Crossfade,
                1.0,
            )
            .unwrap();
        engine.play();

        // Act as the device: drain the ring until the engine has finished both tracks.
        let start = Instant::now();
        let mut played = Vec::new();
        let mut buf = vec![0.0f32; 4096];
        loop {
            let read = ring.read(&mut buf);
            played.extend_from_slice(&buf[..read]);
            if engine.state() == EngineState::Ended && ring.available() == 0 && read == 0 {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(20),
                "the engine never finished: {:?} after {} samples",
                engine.state(),
                played.len()
            );
            thread::sleep(Duration::from_millis(2));
        }

        assert_eq!(engine.track_generation(), 2, "the fade did not take over");
        assert!(!engine.has_next(), "the queued track was consumed");
        // The trigger fires within a chunk of the right place, so the total is the sum
        // of the two tracks minus the fade, give or take one chunk.
        let expected = frames * 2 - rate;
        assert!(
            (played.len() as i64 - expected as i64).abs() <= 4_096,
            "{} frames, expected about {expected}",
            played.len()
        );
        // And the change is reported when the envelope is spent rather than when it
        // starts: the last thing played is the second track, and the position is its
        // own length rather than a continuation of the first one's.
        assert_eq!(engine.position_seconds(), 2.0);
    }

    // ------------------------------------------------------------------
    // Output device switching & Pipeline::reconfigure_device
    // ------------------------------------------------------------------

    struct SwitchableMockOutput {
        config: DeviceConfig,
        metadata: OutputDeviceMetadata,
        producers: Sender<Box<dyn SampleProducer>>,
        fail_on_play: bool,
        dropped_flag: Option<Arc<AtomicBool>>,
    }

    impl AudioOutput for SwitchableMockOutput {
        fn config(&self) -> DeviceConfig {
            self.config
        }

        fn metadata(&self) -> OutputDeviceMetadata {
            self.metadata.clone()
        }

        fn play(&mut self, producer: Box<dyn SampleProducer>) -> Result<(), OutputError> {
            if self.fail_on_play {
                return Err(OutputError::Backend(
                    "simulated stream start failure".to_string(),
                ));
            }
            let _ = self.producers.send(producer);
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

    impl Drop for SwitchableMockOutput {
        fn drop(&mut self) {
            if let Some(flag) = &self.dropped_flag {
                flag.store(true, Ordering::SeqCst);
            }
        }
    }

    #[test]
    fn reconfigure_device_adapts_sample_rate_without_dropping_decoder_or_position() {
        // Play a 2-second 44.1 kHz track on a 44.1 kHz stereo mock output,
        // consume partway, switch to a 48 kHz device mid-playback, and verify
        // playback resumes smoothly at the audible position without resetting
        // track_generation or dropping the decoder.
        let rate_in = 44_100u32;
        let frames_total = rate_in as usize * 2;
        let server = DownloadServer::start(DownloadBehavior {
            body: tone_wav(440.0, frames_total, rate_in),
            ..Default::default()
        });

        let (producers_a, handoff_a) = mpsc::channel();
        let (producers_b, handoff_b) = mpsc::channel();
        let dropped_a = Arc::new(AtomicBool::new(false));
        let dropped_a_flag = Arc::clone(&dropped_a);

        let initial_config = DeviceConfig {
            sample_rate: 44_100,
            channels: 2,
        };
        let initial_meta = OutputDeviceMetadata {
            id: Some("mock:device-a".to_string()),
            name: "Device A".to_string(),
            host: "mock".to_string(),
            is_default: true,
            shared_mode: false,
            buffer_size: Default::default(),
        };

        let engine = Engine::start_with(audio_test_runtime(), move || {
            Ok(Box::new(SwitchableMockOutput {
                config: initial_config,
                metadata: initial_meta,
                producers: producers_a,
                fail_on_play: false,
                dropped_flag: Some(dropped_a_flag),
            }))
        })
        .unwrap();

        let mut auth = test_auth();
        auth.server_url = server.base_url();
        engine
            .load(auth, track("tr-switch"), ReplayGainSettings::NONE)
            .unwrap();
        let initial_gen = engine.track_generation();
        engine.play();

        let mut prod_a = handoff_a
            .recv_timeout(Duration::from_secs(5))
            .expect("initial producer");
        wait_until(Duration::from_secs(5), || {
            engine.ring().available() >= 16_000
        });

        // Drain ~0.35s on device A so audible position is well past zero.
        let mut sink = vec![0.0f32; 4_096];
        for _ in 0..8 {
            // The producer refills asynchronously; on a loaded CI box it can fall
            // behind the 5 ms drain cadence for one pass. Waiting for the samples
            // keeps the test's intent (drain 0.35 s) without asserting the
            // scheduler's timing.
            wait_until(Duration::from_secs(5), || {
                engine.ring().available() >= sink.len()
            });
            assert_eq!(prod_a.fill(&mut sink), sink.len());
            thread::sleep(Duration::from_millis(5));
        }
        let pos_before_switch = engine.position_seconds();
        assert!(
            pos_before_switch > 0.15,
            "audible position must advance before switch, got {pos_before_switch}"
        );
        assert!(
            !dropped_a.load(Ordering::SeqCst),
            "device A must remain alive until switch commits"
        );

        // Switch to 48 kHz device B while playing.
        let new_config = DeviceConfig {
            sample_rate: 48_000,
            channels: 2,
        };
        let new_meta = OutputDeviceMetadata {
            id: Some("mock:device-b".to_string()),
            name: "Device B".to_string(),
            host: "mock".to_string(),
            is_default: false,
            shared_mode: false,
            buffer_size: Default::default(),
        };
        let (switched_cfg, switched_meta) = engine
            .switch_output_with(move || {
                Ok(Box::new(SwitchableMockOutput {
                    config: new_config,
                    metadata: new_meta,
                    producers: producers_b,
                    fail_on_play: false,
                    dropped_flag: None,
                }))
            })
            .unwrap();

        assert_eq!(switched_cfg, new_config);
        assert_eq!(switched_meta.id.as_deref(), Some("mock:device-b"));
        assert_eq!(engine.device_config(), new_config);
        assert!(
            dropped_a.load(Ordering::SeqCst),
            "old output A must be torn down after new output B opens and starts"
        );
        assert_eq!(
            engine.track_generation(),
            initial_gen,
            "device switch must not reload or increment track generation"
        );
        assert_eq!(engine.state(), EngineState::Playing);

        let mut prod_b = handoff_b
            .recv_timeout(Duration::from_secs(5))
            .expect("new device producer");
        wait_until(Duration::from_secs(5), || {
            engine.ring().available() >= 4_096
        });
        let mut out_b = vec![0.0f32; 4_096];
        let written = prod_b.fill(&mut out_b);
        assert_eq!(written, out_b.len());
        assert!(
            peak(&out_b) > 0.25,
            "resumed audio on 48 kHz device must carry real samples"
        );
        assert!(
            (engine.position_seconds() - pos_before_switch).abs() < 0.3,
            "resumed position {} drifted too far from {pos_before_switch}",
            engine.position_seconds()
        );
    }

    #[test]
    fn eq_persists_across_output_device_switch() {
        let rate = 48_000u32;
        let server = DownloadServer::start(DownloadBehavior {
            body: tone_wav(1_000.0, rate as usize * 2, rate),
            ..Default::default()
        });
        let (producers_a, handoff_a) = mpsc::channel();
        let (producers_b, handoff_b) = mpsc::channel();

        let engine = Engine::start_with(audio_test_runtime(), move || {
            Ok(Box::new(SwitchableMockOutput {
                config: DeviceConfig {
                    sample_rate: 48_000,
                    channels: 2,
                },
                metadata: OutputDeviceMetadata::default(),
                producers: producers_a,
                fail_on_play: false,
                dropped_flag: None,
            }))
        })
        .unwrap();

        // Set +12 dB at 1 kHz (band 5) before switch.
        engine.set_eq_band(5, 12.0);
        let mut auth = test_auth();
        auth.server_url = server.base_url();
        engine
            .load(auth, track("tr-eq"), ReplayGainSettings::NONE)
            .unwrap();
        engine.play();
        let mut prod_a = handoff_a.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_until(Duration::from_secs(5), || {
            engine.ring().available() >= 8_192
        });
        let mut warm = vec![0.0f32; 4_096];
        assert_eq!(prod_a.fill(&mut warm), warm.len());

        // Switch to 44.1 kHz output without touching EQ again.
        engine
            .switch_output_with(move || {
                Ok(Box::new(SwitchableMockOutput {
                    config: DeviceConfig {
                        sample_rate: 44_100,
                        channels: 2,
                    },
                    metadata: OutputDeviceMetadata::default(),
                    producers: producers_b,
                    fail_on_play: false,
                    dropped_flag: None,
                }))
            })
            .unwrap();

        let mut prod_b = handoff_b.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_until(Duration::from_secs(5), || {
            engine.ring().available() >= 16_384
        });
        let mut out_b = vec![0.0f32; 16_384];
        assert_eq!(prod_b.fill(&mut out_b), out_b.len());
        // Source is 0.5-amplitude 1 kHz sine; +12 dB EQ lifts amplitude well above 0.5 (> 1.0 before device clip).
        assert!(
            peak(&out_b) > 0.9,
            "EQ boost did not persist across device switch; measured peak {}",
            peak(&out_b)
        );
    }

    #[test]
    fn failed_device_switch_rolls_back_without_dropping_old_output() {
        let rate = 48_000u32;
        let server = DownloadServer::start(DownloadBehavior {
            body: tone_wav(440.0, rate as usize * 2, rate),
            ..Default::default()
        });
        let (producers_a, handoff_a) = mpsc::channel();
        let (producers_fail, _handoff_fail) = mpsc::channel();
        let dropped_a = Arc::new(AtomicBool::new(false));
        let dropped_a_flag = Arc::clone(&dropped_a);

        let orig_cfg = DeviceConfig {
            sample_rate: 48_000,
            channels: 2,
        };
        let orig_meta = OutputDeviceMetadata {
            id: Some("mock:stable-a".to_string()),
            name: "Stable A".to_string(),
            host: "mock".to_string(),
            is_default: true,
            shared_mode: false,
            buffer_size: Default::default(),
        };

        let engine = Engine::start_with(audio_test_runtime(), move || {
            Ok(Box::new(SwitchableMockOutput {
                config: orig_cfg,
                metadata: orig_meta,
                producers: producers_a,
                fail_on_play: false,
                dropped_flag: Some(dropped_a_flag),
            }))
        })
        .unwrap();

        let mut auth = test_auth();
        auth.server_url = server.base_url();
        engine
            .load(auth, track("tr-rb"), ReplayGainSettings::NONE)
            .unwrap();
        engine.play();
        let mut prod_a = handoff_a.recv_timeout(Duration::from_secs(5)).unwrap();
        wait_until(Duration::from_secs(5), || {
            engine.ring().available() >= 4_096
        });

        // Case 1: opening the replacement device fails -> old device stays untouched.
        let open_err = engine
            .switch_output_with(|| Err(OutputError::NoDevice))
            .unwrap_err();
        assert!(matches!(
            open_err,
            EngineError::Output(OutputError::NoDevice)
        ));
        assert!(!dropped_a.load(Ordering::SeqCst));
        assert_eq!(engine.device_config(), orig_cfg);
        assert_eq!(
            engine.device_metadata().id.as_deref(),
            Some("mock:stable-a")
        );

        // Case 2: new device opens at 96 kHz, but starting its stream (`play`) fails ->
        // rolls back pipeline + config + ring to 48 kHz output A and keeps playing.
        let play_err = engine
            .switch_output_with(move || {
                Ok(Box::new(SwitchableMockOutput {
                    config: DeviceConfig {
                        sample_rate: 96_000,
                        channels: 2,
                    },
                    metadata: OutputDeviceMetadata {
                        id: Some("mock:broken-b".to_string()),
                        name: "Broken B".to_string(),
                        ..Default::default()
                    },
                    producers: producers_fail,
                    fail_on_play: true,
                    dropped_flag: None,
                }))
            })
            .unwrap_err();
        assert!(matches!(
            play_err,
            EngineError::Output(OutputError::Backend(_))
        ));
        assert!(
            !dropped_a.load(Ordering::SeqCst),
            "old output A must NOT be dropped on play failure rollback"
        );
        assert_eq!(engine.device_config(), orig_cfg);
        assert_eq!(
            engine.device_metadata().id.as_deref(),
            Some("mock:stable-a")
        );
        assert_eq!(engine.state(), EngineState::Playing);

        wait_until(Duration::from_secs(5), || {
            engine.ring().available() >= 4_096
        });
        let mut out_a = vec![0.0f32; 4_096];
        assert_eq!(prod_a.fill(&mut out_a), out_a.len());
        assert!(
            peak(&out_a) > 0.25,
            "rolled-back device A must still produce audio"
        );
    }

    #[test]
    fn buffer_profile_and_health_reflect_ring_capacity_and_occupancy() {
        let (producers, _handoff) = mpsc::channel();
        let engine = Engine::start_with_profile(
            audio_test_runtime(),
            BufferProfile::HighStability,
            move || {
                Ok(Box::new(SwitchableMockOutput {
                    config: DeviceConfig {
                        sample_rate: 48_000,
                        channels: 2,
                    },
                    metadata: OutputDeviceMetadata::default(),
                    producers,
                    fail_on_play: false,
                    dropped_flag: None,
                }))
            },
        )
        .unwrap();

        let health = engine.buffer_health();
        assert_eq!(health.buffer_profile, BufferProfile::HighStability);
        assert_eq!(health.buffer_target_ms, 1_500);
        assert_eq!(health.ring_capacity_frames, 72_000);
        assert_eq!(health.ring_available_frames, 0);
        assert_eq!(health.ring_occupancy_pct, 0);

        let samples = vec![0.1f32; 36_000 * 2];
        engine.ring().write(&samples);
        let filled = engine.buffer_health();
        assert_eq!(filled.ring_available_frames, 36_000);
        assert_eq!(filled.ring_occupancy_pct, 50);

        engine.set_buffer_profile(BufferProfile::Standard);
        std::thread::sleep(Duration::from_millis(20));
        let shrunk = engine.buffer_health();
        assert_eq!(shrunk.buffer_profile, BufferProfile::Standard);
        assert_eq!(shrunk.buffer_target_ms, RING_TARGET_MS);
    }
}
