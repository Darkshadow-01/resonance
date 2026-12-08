//! Decoding: encoded bytes in, interleaved `f32` samples out (ADR-0005).
//!
//! This is the module that makes codec support *ours*. The webview `<audio>`
//! element and the mobile plugin both hand the job to whatever the platform
//! happens to ship, so playback quality and format support vary with the user's
//! GStreamer install and their OS version. Here, one pure-Rust decoder
//! ([`symphonia`](https://docs.rs/symphonia)) reads the bytes and the answer is
//! the same on every machine and every Android device.
//!
//! **Pull, not push.** [`TrackDecoder::decode_into`] fills a caller-supplied
//! buffer and returns how many frames it wrote — the shape the output callback
//! needs, because a device asks for exactly the number of frames it is about to
//! play. There is no thread, no channel and no allocation on the steady-state
//! path.
//!
//! **Gapless is a decoder setting, not a fudge — where the metadata exists.**
//! Encoders for MP3 and AAC pad the stream with delay and padding samples, so a
//! naive decoder returns a track that is a few thousand samples longer than the
//! artist recorded and every track boundary carries an audible artefact.
//! symphonia is asked for `enable_gapless`, which reads the encoder's own
//! delay/padding metadata and trims it, so for MP3 the frame count this module
//! reports is the frame count the source had. MP4/AAC is different: its delay and
//! padding live in the *container*, not the bitstream, so this module reads them
//! itself — the `edts`/`elst` edit list ffmpeg writes, or the `iTunSMPB` freeform
//! tag some muxers write instead — and trims the head and the tail the same way.
//! See the MP4 priming reader below. A file with neither decodes exactly as it did
//! before, and the mechanism is recorded in ADR-0005.
//!
//! **Seeking is a decoder operation, not a buffer trick.** [`TrackDecoder::seek_to_seconds`]
//! asks the container to jump and then decodes and discards the frames between
//! where the container landed and where the caller asked to be, so the position
//! afterwards is measured rather than assumed. On a networked source the jump is
//! what turns into an HTTP range request — see [`super::source`]. For AAC the jump
//! is asked for a codec frame *earlier* than the target, so the frame the decoder
//! cannot reconstruct cleanly after a jump falls inside that discarded gap instead
//! of being played — see [`AAC_SEEK_PRE_ROLL_FRAMES`].
//!
//! **Not here yet:** Opus — symphonia has no Opus decoder, so an Opus transcode
//! is the one format this engine cannot play, and that limit is recorded in
//! ADR-0005 rather than implied away.

use std::fmt;
use std::io::SeekFrom;
use std::path::Path;

use symphonia::core::audio::{AudioBufferRef, Channels, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{
    Decoder as SymphoniaDecoder, DecoderOptions, CODEC_TYPE_AAC, CODEC_TYPE_NULL,
};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::TimeBase;

/// The codecs this build can decode.
///
/// This is the engine's own declaration of the fact, and it lives next to the
/// decoder that owns it (`symphonia` with `all-codecs`/`all-formats`, ADR-0005)
/// rather than in the frontend, which could only ever assert it.
///
/// **Nothing in the engine branches on it.** An unsupported container is
/// discovered by probing the bytes, and a *proactive* transcode decision — "the
/// engine says it cannot read this, so ask the server for mp3 up front" — is
/// deliberately not made here. What the constant is for is the one consumer that
/// cannot be a compile-time check: `ENGINE_DECODED_FORMATS` in
/// `src/lib/services/formats.ts`, which the landing copy and the playback
/// fallback read. `src/lib/services/__tests__/formats.test.ts` reads *this* list
/// out of *this* file and fails if the two differ, so the mirror is checked
/// against the engine instead of against itself.
///
/// Opus is absent by fact, not by omission: symphonia 0.5.5 has no Opus decoder,
/// so an Opus transcode is the one format this engine cannot play. That limit is
/// recorded in ADR-0005 and pinned by the test below.
pub const DECODED_FORMATS: &[&str] = &[
    "flac", "alac", "mp3", "aac", "vorbis", "wav", "aiff", "pcm", "adpcm",
];

/// Why decoding failed.
///
/// Deliberately not `AppError`: the audio core is used from the output callback,
/// which must never reach into the app's error plumbing, and the three cases the
/// engine actually reacts to differently (retry the request / tell the user the
/// format is unsupported / stop) are not the app's three cases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    /// The container or codec is not one this build can read.
    Unsupported(String),
    /// The stream is damaged, truncated or violates its own container.
    Malformed(String),
    /// The underlying reader failed.
    Io(String),
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecodeError::Unsupported(msg) => write!(f, "Unsupported audio format: {msg}"),
            DecodeError::Malformed(msg) => write!(f, "Malformed audio stream: {msg}"),
            DecodeError::Io(msg) => write!(f, "Audio read failed: {msg}"),
        }
    }
}

impl std::error::Error for DecodeError {}

impl From<SymphoniaError> for DecodeError {
    fn from(err: SymphoniaError) -> Self {
        // Matched on the two kinds the engine treats differently and let the rest
        // fall through: symphonia's error enum is `#[non_exhaustive]`, so
        // enumerating it here would break on a minor upgrade for no benefit.
        match &err {
            SymphoniaError::IoError(io) => DecodeError::Io(io.to_string()),
            SymphoniaError::Unsupported(msg) => DecodeError::Unsupported((*msg).to_string()),
            _ => DecodeError::Malformed(err.to_string()),
        }
    }
}

/// How far *earlier* than the requested position an AAC seek asks the container
/// to land.
///
/// AAC reconstructs each frame from overlapping MDCT windows, so the first packet
/// decoded after a jump has no predecessor to overlap-add with and its **whole**
/// output rings — measured on the fixtures, it overshoots the source (peak 0.87
/// against the tone's 0.50), which is exactly the click a seek can make. A packet
/// decoded *after* that one is exact, because its predecessor is now in hand.
///
/// The container's accurate seek lands on the packet *containing* the target, so
/// the ringing packet always straddles the requested frame and its tail would be
/// played. Asking for a position one codec frame earlier instead makes the ringing
/// packet fall inside the gap the seek already discards, and the first played
/// sample is the source's. The margin is two AAC-LC frames (1024 each), which is
/// also one SBR frame, so a single-packet mis-landing cannot eat the whole
/// pre-roll; the cost is one extra packet decoded per seek, on AAC only.
const AAC_SEEK_PRE_ROLL_FRAMES: u64 = 2 * 1024;

/// One decoded audio track, pulled on demand.
pub struct TrackDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn SymphoniaDecoder>,
    track_id: u32,
    sample_rate: u32,
    channels: usize,
    /// The codec's own short name (`"flac"`, `"pcm_s24le"`, `"aac"`), from the
    /// symphonia registry. Reported so the UI can name what was actually
    /// decoded instead of inferring it from the file extension.
    codec: &'static str,
    /// Bits per source sample, when the container declares it. `None` is an
    /// honest answer for lossy codecs, whose decoded float samples have no
    /// meaningful source bit depth.
    bits_per_sample: Option<u32>,
    total_frames: Option<u64>,
    /// Samples of encoder priming discarded from the head of the stream — MP4's
    /// `elst` edit list offset, zero for every format whose delay lives in the
    /// bitstream (where symphonia's `enable_gapless` already handles it). Kept
    /// because a seek asks the container in *its* units, which still count the
    /// priming this module has trimmed off the front.
    head_frames: u64,
    /// Media frames to ask the container to land *before* the requested position,
    /// so a codec's post-seek warm-up packet is decoded and discarded as part of
    /// the gap instead of being played. Non-zero for AAC only — see
    /// [`AAC_SEEK_PRE_ROLL_FRAMES`].
    seek_pre_roll_frames: u64,
    /// The genuine length of the track in frames, when the container publishes a
    /// presented duration (MP4's edit list) that corrects the raw sample count.
    /// `None` means there is nothing to correct and `total_frames` is the answer.
    presented_frames: Option<u64>,
    /// The track's frame→time scale, as the container declares it. `None` means
    /// the container does not publish one, which makes a sample-accurate seek
    /// impossible to *report* — see [`TrackDecoder::seek_to_seconds`].
    time_base: Option<TimeBase>,
    /// Frames decoded since the start of the track (or since the last seek).
    /// Absolute, so the caller gets a real playback position rather than a count
    /// of what it happened to read.
    position_frames: u64,
    /// The current packet's interleaved samples, plus how far into them we are.
    buffer: SampleBuffer<f32>,
    buffer_frames: u64,
    cursor: usize,
}

impl TrackDecoder {
    /// Open a source for decoding.
    ///
    /// `extension` is only a hint for the container sniffers — `"flac"`, `"mp3"`,
    /// `"m4a"` — and may be `None`; symphonia identifies most streams from their
    /// leading bytes regardless.
    pub fn open(
        mut source: Box<dyn MediaSource>,
        extension: Option<&str>,
    ) -> Result<Self, DecodeError> {
        // Read the container's own priming metadata *before* handing the source
        // to symphonia. MP4 declares the encoder delay in its `elst` edit list,
        // which symphonia's `enable_gapless` does not consult, so the delay would
        // otherwise land at the head of every AAC track. The read rewinds the
        // source; a source that cannot be read as MP4 leaves it untouched.
        let priming = read_mp4_priming(&mut *source);

        let stream = MediaSourceStream::new(source, MediaSourceStreamOptions::default());

        let mut hint = Hint::new();
        if let Some(extension) = extension {
            hint.with_extension(extension);
        }

        let probed = symphonia::default::get_probe().format(
            &hint,
            stream,
            &FormatOptions {
                // Trim encoder delay/padding using the encoder's own metadata.
                // Without this every MP3 track boundary carries extra samples
                // and gapless playback is impossible. It only helps where the
                // metadata exists: MP4/AAC carries none in the bitstream, which
                // is why the edit list is read separately (see `read_mp4_priming`).
                enable_gapless: true,
                ..FormatOptions::default()
            },
            &MetadataOptions::default(),
        )?;

        let format = probed.format;
        let (track_id, params) = {
            let track = format
                .tracks()
                .iter()
                .find(|track| track.codec_params.codec != CODEC_TYPE_NULL)
                .ok_or_else(|| {
                    DecodeError::Unsupported("the stream has no decodable audio track".to_string())
                })?;
            (track.id, track.codec_params.clone())
        };

        let decoder = symphonia::default::get_codecs().make(&params, &DecoderOptions::default())?;
        let codec = symphonia::default::get_codecs()
            .get_codec(params.codec)
            .map(|descriptor| descriptor.short_name)
            .unwrap_or("unknown");

        // The container often knows the rate and channel layout, but not always:
        // AAC in MP4 declares neither, and they only become known when the
        // decoder produces its first packet. So these are a starting point —
        // `refill` corrects them from the decoder's own spec, which is also why
        // the frame buffer starts empty and is reallocated on that first packet.
        let mut track_decoder = Self {
            format,
            decoder,
            track_id,
            sample_rate: params.sample_rate.unwrap_or(0),
            channels: params.channels.map(|layout| layout.count()).unwrap_or(0),
            codec,
            bits_per_sample: params.bits_per_sample,
            total_frames: params.n_frames,
            head_frames: 0,
            seek_pre_roll_frames: if params.codec == CODEC_TYPE_AAC {
                AAC_SEEK_PRE_ROLL_FRAMES
            } else {
                0
            },
            presented_frames: None,
            time_base: params.time_base,
            position_frames: 0,
            buffer: SampleBuffer::new(
                0,
                SignalSpec::new(
                    params.sample_rate.unwrap_or(44_100),
                    params.channels.unwrap_or(Channels::FRONT_LEFT),
                ),
            ),
            buffer_frames: 0,
            cursor: 0,
        };

        // Prime with the first audio packet. "This stream has no audio in it" is
        // a real answer and belongs at open time, and priming means every caller
        // afterwards has a true sample rate, a true channel count and samples
        // already waiting, instead of an empty first read it has to guess about.
        if !track_decoder.refill()? {
            return Err(DecodeError::Unsupported(
                "the stream contains no audio packets".to_string(),
            ));
        }

        // Now that the decoder has told us the true sample rate, turn the
        // container's raw edit-list numbers into frame counts and trim the
        // head. The tail needs no work: `presented_frames` becomes the track's
        // reported length and `decode_into` stops there.
        if let Some(priming) = priming {
            if let Some((head, presented)) = priming.to_trim(track_decoder.sample_rate) {
                track_decoder.discard_frames(head)?;
                track_decoder.head_frames = head;
                track_decoder.presented_frames = Some(presented);
            }
        }

        Ok(track_decoder)
    }

    /// Open a file on disk, hinting the container from its extension.
    pub fn open_file(path: &Path) -> Result<Self, DecodeError> {
        let file = std::fs::File::open(path).map_err(|e| DecodeError::Io(e.to_string()))?;
        let extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase);
        Self::open(Box::new(file), extension.as_deref())
    }

    /// The stream's sample rate in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// The stream's channel count.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// The codec's short registry name, as decoded.
    pub fn codec(&self) -> &'static str {
        self.codec
    }

    /// Bits per source sample, when the container declares it.
    pub fn bits_per_sample(&self) -> Option<u32> {
        self.bits_per_sample
    }

    /// Total frames, when the container declares it.
    ///
    /// Lossless containers (FLAC, WAV) always do; a stream served over HTTP
    /// without a length may not, which is why this is an `Option` rather than a
    /// number the engine would have to invent.
    ///
    /// When the container publishes a *presented* duration that corrects its raw
    /// sample count — MP4's edit list, whose sample count includes the encoder's
    /// priming and padding — that corrected length wins, because it is the length
    /// the listener actually hears.
    pub fn total_frames(&self) -> Option<u64> {
        self.effective_total()
    }

    /// The length the engine reports: the presented duration when the container
    /// gave one, otherwise the container's own frame count.
    fn effective_total(&self) -> Option<u64> {
        self.presented_frames.or(self.total_frames)
    }

    /// Track length in seconds, when the container declares a frame count.
    pub fn duration_seconds(&self) -> Option<f64> {
        let frames = self.effective_total()? as f64;
        Some(frames / f64::from(self.sample_rate))
    }

    /// Frames decoded so far — an absolute playback position, counted from the
    /// start of the track and reset by [`TrackDecoder::seek_to_seconds`].
    pub fn position_frames(&self) -> u64 {
        self.position_frames
    }

    /// [`TrackDecoder::position_frames`] in seconds.
    pub fn position_seconds(&self) -> f64 {
        if self.sample_rate == 0 {
            return 0.0;
        }
        self.position_frames as f64 / f64::from(self.sample_rate)
    }

    /// Seek to `seconds` from the start of the track, returning the frame the
    /// decoder is now positioned at.
    ///
    /// The seek is **accurate**, not approximate: the container is asked to jump
    /// (cheaply, to the enclosing packet) and the frames between that packet and
    /// the requested time are then decoded and discarded. So the returned frame
    /// is a measurement, and the caller can trust it for a progress bar or for
    /// joining a crossfade at the right sample.
    ///
    /// A negative or NaN `seconds` means the start of the track, and a request
    /// past the end lands at the end (where `decode_into` returns `Ok(0)`), which
    /// is what lets a scrubber clamp without special-casing.
    ///
    /// Fails with [`DecodeError::Unsupported`] when the container publishes no
    /// time base — without one there is no way to know where the seek landed, and
    /// reporting the request instead of the position would make the progress bar
    /// lie. No format this build can decode has hit that yet; the test below
    /// pins the behaviour either way.
    pub fn seek_to_seconds(&mut self, seconds: f64) -> Result<u64, DecodeError> {
        let rate = self.sample_rate.max(1);
        let seconds = if seconds.is_nan() || seconds < 0.0 {
            0.0
        } else {
            seconds
        };

        // Ask the container in its own units when it declares a scale, so the
        // reader can land as close as it can before we refine.
        let total = self.effective_total();
        let mut target_frames = (seconds * f64::from(rate)).round() as u64;
        if let Some(total) = total {
            target_frames = target_frames.min(total);
        }

        // The container's timeline still counts the head priming this module
        // trimmed off the front, so a request in *track* frames becomes a request
        // in *media* frames by adding it back.
        let media_target = target_frames.saturating_add(self.head_frames);

        let landed_media = match self.time_base {
            Some(base) => {
                // Ask for a frame that exists. Some containers (FLAC, MP4) refuse
                // a seek to the frame *after* the last one, while others (WAV,
                // MP3) accept it happily — so asking for `total` would make
                // "seek past the end" work for two formats and fail for two.
                // Asking for the last frame instead, then discarding the one
                // frame between it and the target, lands everyone at the end.
                let seek_frames = match total {
                    Some(total) if total > 0 && target_frames >= total => {
                        media_target.saturating_sub(1)
                    }
                    _ => media_target,
                };
                // Land one codec frame early for codecs whose first packet after
                // a jump rings, so that packet falls inside the gap below rather
                // than at the start of playback — see [`AAC_SEEK_PRE_ROLL_FRAMES`].
                let seek_frames = seek_frames.saturating_sub(self.seek_pre_roll_frames);
                let ts = seconds_to_ts(seek_frames, base, rate);
                let seeked = self.format.seek(
                    SeekMode::Accurate,
                    SeekTo::TimeStamp {
                        ts,
                        track_id: self.track_id,
                    },
                )?;
                // Stay in the container's *media* frames: the head priming this
                // module trimmed off the front is still on that timeline, and the
                // gap below is a media-frame distance.
                ts_to_frames(seeked.actual_ts, base, rate)
            }
            None => {
                return Err(DecodeError::Unsupported(
                    "the container declares no time base, so seeking is not available".to_string(),
                ));
            }
        };

        // Everything still in the packet buffer belongs to the old position.
        // Marking it consumed (rather than zeroing the cursor) keeps `refill`
        // from handing those samples back.
        self.cursor = self.buffer.samples().len();

        // Decode the gap between the container's landing point and the request.
        // An accurate seek only guarantees the packet *containing* the target, so
        // this is what makes the position a measurement. It goes through
        // `discard_frames`, not `decode_into`, because the latter stops at the
        // presented end — which a pre-rolled seek has to read past to reach the
        // target, and which is exactly where the warm-up packet sits.
        let discarded = self.discard_frames(media_target.saturating_sub(landed_media))?;

        // Track frames: the media position counts the head priming, which is not
        // part of what the caller counts. When the stream ends before the target
        // (a truncated track), this reports where it actually stopped rather than
        // the request.
        self.position_frames = landed_media
            .saturating_add(discarded)
            .saturating_sub(self.head_frames);
        Ok(self.position_frames)
    }

    /// Decode the next block into `out`, returning how many **frames** were
    /// written — `Ok(0)` means the stream ended.
    ///
    /// `out` is interleaved, so it must hold at least one whole frame
    /// (`channels()` samples); a buffer too small for even one frame returns
    /// `Ok(0)` rather than silently dropping samples.
    pub fn decode_into(&mut self, out: &mut [f32]) -> Result<usize, DecodeError> {
        let frame_len = self.channels.max(1);
        let mut max_frames = out.len() / frame_len;
        // Stop at the track's real end. The container's raw sample count can
        // overrun the presented length by the encoder's padding samples (MP4), and
        // reading past the end would both extend the track and mis-report the
        // position.
        if let Some(total) = self.presented_frames {
            let remaining =
                usize::try_from(total.saturating_sub(self.position_frames)).unwrap_or(usize::MAX);
            max_frames = max_frames.min(remaining);
        }
        let mut written = 0;

        while written < max_frames {
            let available = self.buffer.samples().len();
            if self.cursor < available {
                let frames_left = (available - self.cursor) / frame_len;
                let take = frames_left.min(max_frames - written);
                if take == 0 {
                    // A partial frame at the tail of the packet — drop it rather
                    // than misalign everything after it.
                    self.cursor = available;
                    continue;
                }
                let count = take * frame_len;
                let start = written * frame_len;
                out[start..start + count]
                    .copy_from_slice(&self.buffer.samples()[self.cursor..self.cursor + count]);
                self.cursor += count;
                written += take;
                continue;
            }

            if !self.refill()? {
                break;
            }
        }

        self.position_frames += written as u64;
        Ok(written)
    }

    /// Consume up to `n` decoded frames without reporting them as played,
    /// returning how many were actually consumed (`n`, unless the stream ended
    /// first).
    ///
    /// Used at open to drop the encoder's priming samples from the head of an
    /// MP4 track, and by [`TrackDecoder::seek_to_seconds`] to skip the gap
    /// between where the container landed and where the caller asked to be. Like
    /// [`TrackDecoder::decode_into`] it refills on demand, but it deliberately
    /// does **not** advance `position_frames`: the caller decides what the
    /// discarded samples mean (nothing, at open; warm-up plus gap, after a seek).
    fn discard_frames(&mut self, n: u64) -> Result<u64, DecodeError> {
        let frame_len = self.channels.max(1);
        let mut remaining = n;
        while remaining > 0 {
            let available = self.buffer.samples().len();
            if self.cursor < available {
                let frames_left = ((available - self.cursor) / frame_len) as u64;
                if frames_left == 0 {
                    // A partial frame at the tail of the packet — drop it rather
                    // than misalign everything after it.
                    self.cursor = available;
                    continue;
                }
                let take = frames_left.min(remaining);
                self.cursor += (take as usize) * frame_len;
                remaining -= take;
                continue;
            }
            if !self.refill()? {
                break;
            }
        }
        Ok(n - remaining)
    }

    /// Pull packets until one yields audio for our track. `Ok(false)` is the end
    /// of the stream; `true` means [`TrackDecoder::buffer`] holds fresh samples.
    fn refill(&mut self) -> Result<bool, DecodeError> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(packet) => packet,
                // A short read is how a stream ends; anything else is a real
                // failure and must not be mistaken for one.
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(err) => return Err(DecodeError::from(err)),
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            // Decode into a binding first: the returned buffer borrows the
            // decoder, and `store` needs the *other* fields of `self`, which the
            // borrow checker only allows when they are named separately.
            let decoded = self.decoder.decode(&packet);
            match decoded {
                Ok(decoded) => {
                    // Take the spec from the decoder rather than the container —
                    // see the note in `open`. Field-level borrows keep this
                    // legal while `decoded` still borrows the decoder.
                    self.sample_rate = decoded.spec().rate;
                    self.channels = decoded.spec().channels.count();
                    store(
                        &mut self.buffer,
                        &mut self.buffer_frames,
                        &mut self.cursor,
                        &decoded,
                    );
                    return Ok(true);
                }
                // A single damaged packet is skipped, not fatal: a lossy stream
                // with one bad frame should play on rather than stop.
                Err(SymphoniaError::DecodeError(_)) => continue,
                Err(SymphoniaError::IoError(err))
                    if err.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(err) => return Err(DecodeError::from(err)),
            }
        }
    }
}

/// Convert an absolute frame index into the container's timestamp units.
///
/// `time_base` is "seconds per tick": `seconds = ts × numer / denom`. So
/// `ts = frames / rate × denom / numer`, which for the common `1/rate` scale
/// reduces to `ts == frames`.
fn seconds_to_ts(frames: u64, time_base: TimeBase, rate: u32) -> u64 {
    let numer = f64::from(time_base.numer.max(1));
    let denom = f64::from(time_base.denom.max(1));
    (frames as f64 * denom / (numer * f64::from(rate.max(1)))).round() as u64
}

/// The inverse of [`seconds_to_ts`]: the frame index a container timestamp
/// corresponds to.
fn ts_to_frames(ts: u64, time_base: TimeBase, rate: u32) -> u64 {
    let numer = f64::from(time_base.numer.max(1));
    let denom = f64::from(time_base.denom.max(1));
    (ts as f64 * numer * f64::from(rate.max(1)) / denom).round() as u64
}

/// Interleave a decoded packet into the reusable buffer, growing it when a
/// packet is larger than anything seen so far.
fn store(
    buffer: &mut SampleBuffer<f32>,
    buffer_frames: &mut u64,
    cursor: &mut usize,
    decoded: &AudioBufferRef<'_>,
) {
    let frames = decoded.frames() as u64;
    if *buffer_frames < frames {
        *buffer = SampleBuffer::<f32>::new(frames, *decoded.spec());
        *buffer_frames = frames;
    }
    buffer.copy_interleaved_ref(decoded.clone());
    *cursor = 0;
}

// ---------------------------------------------------------------------------
// MP4 priming: the container's own gapless metadata (ticket 47)
// ---------------------------------------------------------------------------
//
// MP3 gets its delay and padding trimmed by symphonia's `enable_gapless` because
// those sizes live in the bitstream. MP4/AAC is different: the encoder's delay
// and the padding are declared in the *container*, in one of two places —
// - an edit list, `moov/trak/edts/elst`, where the first entry's `media_time` is
//   the number of media samples to discard from the head and its
//   `segment_duration` (in the movie timescale) is the presented length; this is
//   what ffmpeg and every ISO-BMFF muxer we can produce writes;
// - an iTunes freeform tag, `moov/udta/meta/ilst/----` named `iTunSMPB`, whose
//   value is the encoder delay, the padding and the original sample count in hex;
//   ffmpeg's own demuxer reads it (verified: stripping the edit list and adding
//   the tag moves ffmpeg's decode by exactly the delay), so it is handled as the
//   fallback for files whose muxer wrote no edit list.
//
// symphonia reads neither, so without this an AAC track carries ~23 ms of garbage
// at the head and reports a duration longer than the one the artist recorded.
//
// This is deliberately conservative: anything that is not a well-formed MP4 with
// a sound track and usable metadata is left exactly as it was.

/// The largest `moov` this will read into memory. A `moov` is metadata and is
/// small in practice; the cap is only so a malformed size field cannot make us
/// allocate without bound.
const MAX_MOOV_BYTES: u64 = 16 * 1024 * 1024;

/// Priming metadata read out of an MP4 `moov`, in whichever form the file
/// carries — still to be converted with the sample rate, which is not known until
/// the decoder has run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mp4Priming {
    /// An `elst` edit list entry, whose numbers are in the container's timescales.
    EditList {
        /// `mvhd` timescale — the units `movie_duration` is expressed in.
        movie_timescale: u32,
        /// `mdhd` timescale — the units `media_time` is expressed in.
        media_timescale: u32,
        /// `elst[0].media_time`: samples of encoder delay at the head.
        media_time: u64,
        /// `elst[0].segment_duration`: the presented length (movie units).
        movie_duration: u64,
    },
    /// An `iTunSMPB` freeform tag, whose numbers are already media samples.
    ITunesDelay {
        /// Encoder delay — samples to discard from the head.
        delay: u64,
        /// Original sample count — the presented length.
        original: u64,
    },
}

impl Mp4Priming {
    /// Convert to `(head_frames, presented_frames)` at `rate`.
    ///
    /// `None` when the numbers do not describe a trimmable track — a zero rate, a
    /// zero presented length, or a head that is not strictly inside it — so the
    /// caller falls back to the container's own frame count.
    fn to_trim(self, rate: u32) -> Option<(u64, u64)> {
        if rate == 0 {
            return None;
        }
        let (head, presented) = match self {
            Mp4Priming::EditList {
                movie_timescale,
                media_timescale,
                media_time,
                movie_duration,
            } => {
                let media = u128::from(media_timescale.max(1));
                let movie = u128::from(movie_timescale.max(1));
                let rate = u128::from(rate);
                (
                    u64::try_from(u128::from(media_time) * rate / media).ok()?,
                    u64::try_from(u128::from(movie_duration) * rate / movie).ok()?,
                )
            }
            // `iTunSMPB` is expressed at the media sample rate already.
            Mp4Priming::ITunesDelay { delay, original } => (delay, original),
        };
        if presented == 0 || head >= presented {
            return None;
        }
        Some((head, presented))
    }
}

/// Read MP4 priming metadata from a seekable source, rewinding it afterwards.
///
/// Returns `None` — never an error — for anything that is not an MP4, or whose
/// boxes are absent or unparseable: the caller then decodes the stream exactly as
/// it did before this existed.
fn read_mp4_priming(source: &mut dyn MediaSource) -> Option<Mp4Priming> {
    let priming = read_mp4_priming_inner(source).ok().flatten();
    // Rewind whether we found anything or not, so the probe sees the whole stream
    // from the start.
    let _ = source.seek(SeekFrom::Start(0));
    priming
}

fn read_mp4_priming_inner(source: &mut dyn MediaSource) -> std::io::Result<Option<Mp4Priming>> {
    source.seek(SeekFrom::Start(0))?;

    let mut first = true;
    loop {
        let Some(header) = read_box_header(source)? else {
            return Ok(None);
        };
        if first {
            // ISO base media files open with `ftyp`; anything else is not MP4 as
            // far as this reader is concerned.
            if &header.kind != b"ftyp" {
                return Ok(None);
            }
            first = false;
        }
        if &header.kind == b"moov" {
            if header.payload_len == 0 || header.payload_len > MAX_MOOV_BYTES {
                return Ok(None);
            }
            let mut buf = vec![0u8; header.payload_len as usize];
            if source.read_exact(&mut buf).is_err() {
                return Ok(None);
            }
            return Ok(parse_moov(&buf));
        }
        // Skip this box. An unknown size (`0`) overflows the add and ends the
        // walk, which is correct: `moov` comes before such a box or not at all.
        let Some(next) = header.payload_start.checked_add(header.payload_len) else {
            return Ok(None);
        };
        if source.seek(SeekFrom::Start(next)).is_err() {
            return Ok(None);
        }
    }
}

/// An ISO-BMFF box header, with the reader positioned just past it.
struct BoxHeader {
    kind: [u8; 4],
    payload_start: u64,
    payload_len: u64,
}

fn read_box_header(source: &mut dyn MediaSource) -> std::io::Result<Option<BoxHeader>> {
    let start = source.stream_position()?;
    let mut head = [0u8; 8];
    if source.read_exact(&mut head).is_err() {
        return Ok(None);
    }
    let size32 = u32::from_be_bytes([head[0], head[1], head[2], head[3]]);
    let kind = [head[4], head[5], head[6], head[7]];
    let (payload_start, payload_len) = match size32 {
        // `1` means a 64-bit size follows the type.
        1 => {
            let mut ext = [0u8; 8];
            if source.read_exact(&mut ext).is_err() {
                return Ok(None);
            }
            (start + 16, u64::from_be_bytes(ext).saturating_sub(16))
        }
        // `0` means "to the end of the file", which we cannot skip past.
        0 => (start + 8, u64::MAX),
        _ => {
            let size = u64::from(size32);
            if size < 8 {
                return Ok(None);
            }
            (start + 8, size - 8)
        }
    };
    Ok(Some(BoxHeader {
        kind,
        payload_start,
        payload_len,
    }))
}

/// A child box inside an in-memory container payload: `(kind, payload_start,
/// payload_end, next_offset)`.
fn child_box(buf: &[u8], off: usize, end: usize) -> Option<([u8; 4], usize, usize, usize)> {
    if off.checked_add(8)? > end {
        return None;
    }
    let size32 = u32::from_be_bytes([buf[off], buf[off + 1], buf[off + 2], buf[off + 3]]);
    let kind = [buf[off + 4], buf[off + 5], buf[off + 6], buf[off + 7]];
    let (size, header) = match size32 {
        1 => {
            if off.checked_add(16)? > end {
                return None;
            }
            let size = u64::from_be_bytes(buf[off + 8..off + 16].try_into().ok()?);
            (usize::try_from(size).ok()?, 16)
        }
        0 => (end - off, 8),
        _ => (size32 as usize, 8),
    };
    if size < header {
        return None;
    }
    let box_end = off.checked_add(size)?;
    if box_end > end {
        return None;
    }
    Some((kind, off + header, box_end, box_end))
}

/// The payload span of the first child of `name` in `buf[off..end]`.
fn find_box(buf: &[u8], off: usize, end: usize, name: &[u8; 4]) -> Option<(usize, usize)> {
    let mut cursor = off;
    while let Some((kind, payload_start, payload_end, next)) = child_box(buf, cursor, end) {
        if &kind == name {
            return Some((payload_start, payload_end));
        }
        if next <= cursor {
            return None;
        }
        cursor = next;
    }
    None
}

fn parse_moov(moov: &[u8]) -> Option<Mp4Priming> {
    let (mvhd_start, mvhd_end) = find_box(moov, 0, moov.len(), b"mvhd")?;
    let movie_timescale = fullbox_timescale(&moov[mvhd_start..mvhd_end])?;

    let mut cursor = 0;
    while let Some((kind, payload_start, payload_end, next)) = child_box(moov, cursor, moov.len()) {
        if &kind == b"trak" {
            if let Some(priming) = parse_trak(&moov[payload_start..payload_end], movie_timescale) {
                return Some(priming);
            }
        }
        if next <= cursor {
            return None;
        }
        cursor = next;
    }

    // No edit list: fall back to the iTunes tag, which some muxers write instead.
    parse_itunsmpb(moov)
}

fn parse_trak(trak: &[u8], movie_timescale: u32) -> Option<Mp4Priming> {
    let (mdia_start, mdia_end) = find_box(trak, 0, trak.len(), b"mdia")?;
    let mdia = &trak[mdia_start..mdia_end];

    // Only a sound track carries audio priming; a cover-art or video track must
    // not be mistaken for one.
    let (hdlr_start, hdlr_end) = find_box(mdia, 0, mdia.len(), b"hdlr")?;
    let hdlr = &mdia[hdlr_start..hdlr_end];
    if hdlr.len() < 12 || &hdlr[8..12] != b"soun" {
        return None;
    }

    let (mdhd_start, mdhd_end) = find_box(mdia, 0, mdia.len(), b"mdhd")?;
    let media_timescale = fullbox_timescale(&mdia[mdhd_start..mdhd_end])?;

    let (edts_start, edts_end) = find_box(trak, 0, trak.len(), b"edts")?;
    let edts = &trak[edts_start..edts_end];
    let (elst_start, elst_end) = find_box(edts, 0, edts.len(), b"elst")?;
    let (media_time, movie_duration) = parse_elst(&edts[elst_start..elst_end])?;

    Some(Mp4Priming::EditList {
        movie_timescale,
        media_timescale,
        media_time,
        movie_duration,
    })
}

/// Read the `iTunSMPB` freeform tag: `moov/udta/meta/ilst/----` where a `mean`
/// child is `com.apple.iTunes`, a `name` child is `iTunSMPB`, and a `data` child
/// carries a text value whose second, third and fourth hex fields are the encoder
/// delay, the padding and the original sample count.
fn parse_itunsmpb(moov: &[u8]) -> Option<Mp4Priming> {
    let (udta_start, udta_end) = find_box(moov, 0, moov.len(), b"udta")?;
    let udta = &moov[udta_start..udta_end];

    // `meta` is a full box, so its children begin four bytes in.
    let (meta_start, meta_end) = find_box(udta, 0, udta.len(), b"meta")?;
    if meta_end - meta_start < 4 {
        return None;
    }
    let meta = &udta[meta_start + 4..meta_end];

    let (ilst_start, ilst_end) = find_box(meta, 0, meta.len(), b"ilst")?;
    let ilst = &meta[ilst_start..ilst_end];

    // Walk the freeform atoms for one whose `mean`/`name` name the tag.
    let mut cursor = 0;
    while let Some((kind, payload_start, payload_end, next)) = child_box(ilst, cursor, ilst.len()) {
        if &kind == b"----" {
            if let Some(value) = parse_freeform(&ilst[payload_start..payload_end]) {
                if let Some((delay, original)) = parse_itunsmpb_value(&value) {
                    return Some(Mp4Priming::ITunesDelay { delay, original });
                }
            }
        }
        if next <= cursor {
            return None;
        }
        cursor = next;
    }
    None
}

/// The `data` bytes of a freeform atom whose `mean` is `com.apple.iTunes` and
/// whose `name` is `iTunSMPB`.
fn parse_freeform(atom: &[u8]) -> Option<Vec<u8>> {
    let mut mean_is_apple = false;
    let mut name_is_tag = false;
    let mut data = None;

    let mut cursor = 0;
    while let Some((kind, payload_start, payload_end, next)) = child_box(atom, cursor, atom.len()) {
        let payload = &atom[payload_start..payload_end];
        if &kind == b"mean" {
            mean_is_apple = payload.len() >= 4 && &payload[4..] == b"com.apple.iTunes";
        } else if &kind == b"name" {
            name_is_tag = payload.len() >= 4 && &payload[4..] == b"iTunSMPB";
        } else if &kind == b"data" {
            // `data` is a full box with a type/locale word before the value.
            if payload.len() >= 8 {
                data = Some(payload[8..].to_vec());
            }
        }
        if next <= cursor {
            return None;
        }
        cursor = next;
    }

    if mean_is_apple && name_is_tag {
        data
    } else {
        None
    }
}

/// The `iTunSMPB` text value: ` 00000000 <delay> <padding> <original> <…>`, all
/// hex sample counts. Delay and original are what a trim needs; the rest is
/// checksum/unknown and is ignored.
fn parse_itunsmpb_value(value: &[u8]) -> Option<(u64, u64)> {
    let text = std::str::from_utf8(value).ok()?;
    let mut fields = text.split_whitespace();
    let _unused = fields.next()?;
    let delay = u64::from_str_radix(fields.next()?, 16).ok()?;
    let _padding = u64::from_str_radix(fields.next()?, 16).ok()?;
    let original = u64::from_str_radix(fields.next()?, 16).ok()?;
    Some((delay, original))
}

/// The timescale field of a `mvhd`/`mdhd` full box — after version+flags and the
/// creation/modification times, which are 32-bit in version 0 and 64-bit in
/// version 1.
fn fullbox_timescale(payload: &[u8]) -> Option<u32> {
    match payload.first()? {
        0 if payload.len() >= 16 => Some(u32::from_be_bytes(payload[12..16].try_into().ok()?)),
        1 if payload.len() >= 24 => Some(u32::from_be_bytes(payload[20..24].try_into().ok()?)),
        _ => None,
    }
}

/// The first edit entry's `(media_time, segment_duration)`. `media_time` is the
/// number of media samples to skip at the head; `segment_duration` is the
/// presented length in *movie* units. An empty edit (`media_time == -1`) is not a
/// trim we can apply and returns `None`.
fn parse_elst(payload: &[u8]) -> Option<(u64, u64)> {
    let version = *payload.first()?;
    if payload.len() < 8 {
        return None;
    }
    let count = u32::from_be_bytes(payload[4..8].try_into().ok()?);
    if count == 0 {
        return None;
    }
    match version {
        0 if payload.len() >= 16 => {
            let duration = u64::from(u32::from_be_bytes(payload[8..12].try_into().ok()?));
            let media_time = u32::from_be_bytes(payload[12..16].try_into().ok()?);
            if media_time == u32::MAX {
                return None;
            }
            Some((u64::from(media_time), duration))
        }
        1 if payload.len() >= 24 => {
            let duration = u64::from_be_bytes(payload[8..16].try_into().ok()?);
            let media_time = i64::from_be_bytes(payload[16..24].try_into().ok()?);
            Some((u64::try_from(media_time).ok()?, duration))
        }
        _ => None,
    }
}

impl fmt::Debug for TrackDecoder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TrackDecoder")
            .field("sample_rate", &self.sample_rate)
            .field("channels", &self.channels)
            .field("total_frames", &self.total_frames)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    /// The reference tone: 0.25 s of a 440 Hz sine at amplitude 0.5, 44.1 kHz,
    /// mono. Generated by `scripts/audio-fixtures.sh`.
    const TONE_FRAMES: usize = 11_025;
    const TONE_RATE: u32 = 44_100;
    const TONE_SECONDS: f64 = 0.25;
    const TONE_PEAK: f32 = 0.5;
    /// 440 Hz for 0.25 s crosses zero 2 × 440 × 0.25 = 220 times.
    const TONE_CROSSINGS: usize = 220;

    const LOSSLESS: [&str; 2] = ["tone.wav", "tone.flac"];
    /// Formats that decode to exactly the source tone, with no container
    /// correction needed — the AAC/MP4 case is trimmed too, but its lossy decode
    /// is pinned by its own test rather than folded into these exact assertions.
    const TRIMMED: [&str; 3] = ["tone.wav", "tone.flac", "tone.mp3"];
    const ALL_FORMATS: [&str; 4] = ["tone.wav", "tone.flac", "tone.mp3", "tone.m4a"];

    fn fixture(name: &str) -> String {
        format!("{}/tests/fixtures/audio/{name}", env!("CARGO_MANIFEST_DIR"))
    }

    fn open(name: &str) -> TrackDecoder {
        TrackDecoder::open_file(Path::new(&fixture(name)))
            .unwrap_or_else(|err| panic!("failed to open {name}: {err}"))
    }

    fn bytes_source(bytes: Vec<u8>) -> Box<dyn MediaSource> {
        Box::new(std::io::Cursor::new(bytes))
    }

    /// Decode a whole fixture in `chunk_frames`-sized reads, the way the output
    /// callback will, and return the interleaved samples.
    fn decode_all(name: &str, chunk_frames: usize) -> Vec<f32> {
        let mut decoder = open(name);
        let channels = decoder.channels().max(1);
        let mut out = vec![0.0f32; chunk_frames * channels];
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

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0f32, |max, s| max.max(s.abs()))
    }

    /// The first frame whose magnitude clears a fifth of the tone — where the
    /// audible signal begins, used to prove priming was trimmed rather than left.
    fn onset(samples: &[f32]) -> usize {
        samples
            .iter()
            .position(|s| s.abs() > TONE_PEAK / 5.0)
            .unwrap_or(samples.len())
    }

    fn zero_crossings(samples: &[f32]) -> usize {
        samples
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count()
    }

    // -----------------------------------------------------------------------
    // The codec declaration: owned here, mirrored by the frontend, guarded
    // -----------------------------------------------------------------------

    /// The Rust half of the capability invariant. The frontend guard
    /// (`src/lib/services/__tests__/formats.test.ts`) reads `DECODED_FORMATS`
    /// out of this file and holds `ENGINE_DECODED_FORMATS` equal to it; this test
    /// owns the facts that must not be edited away here — the membership the
    /// landing copy relies on, and Opus's absence.
    #[test]
    fn decoded_formats_declare_the_codecs_and_exclude_opus() {
        for codec in [
            "flac", "alac", "mp3", "aac", "vorbis", "wav", "aiff", "pcm", "adpcm",
        ] {
            assert!(DECODED_FORMATS.contains(&codec), "missing {codec}");
        }
        assert!(
            !DECODED_FORMATS.contains(&"opus"),
            "symphonia 0.5.5 has no Opus decoder, so an Opus transcode is \
             unplayable by this engine (ADR-0005): do not add `opus` here"
        );
        // The list is compared by equality on the frontend side, so a duplicate
        // would silently change what "equal" means.
        let mut sorted = DECODED_FORMATS.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(
            sorted.len(),
            DECODED_FORMATS.len(),
            "duplicate codec id in DECODED_FORMATS"
        );
    }

    // -----------------------------------------------------------------------
    // Length: the one number the gapless rule and the progress bar both trust
    // -----------------------------------------------------------------------

    #[test]
    fn lossless_formats_decode_to_the_exact_source_length() {
        for name in LOSSLESS {
            assert_eq!(decode_all(name, 1024).len(), TONE_FRAMES, "{name}");
        }
    }

    #[test]
    fn flac_decodes_bit_identically_to_wav() {
        // Lossless means lossless: the FLAC path must hand the DSP the very same
        // samples the WAV path does, or every comparison between formats is a
        // lie. This holds exactly — all 11025 samples equal, at zero tolerance.
        //
        // It only holds because both fixtures are 16-bit. The first run of this
        // test failed by 2^-16 per sample, and the cause was the fixture, not
        // the decoder: ffmpeg had written a 24-bit FLAC from the float source,
        // a finer master than the 16-bit WAV. `scripts/audio-fixtures.sh` now
        // pins `-sample_fmt s16`, which is what makes this assertion mean what
        // it says rather than what the encoder felt like producing.
        assert_eq!(decode_all("tone.wav", 1024), decode_all("tone.flac", 1024));
    }

    #[test]
    fn mp3_is_gapless_trimmed_to_the_source_length() {
        // This file carries 1105 samples of encoder delay and 542 of padding,
        // which symphonia reads out of the LAME header (`delay: Some(1105)`,
        // `padding: Some(542)`). Without `enable_gapless` the decoded track
        // would be 1647 samples longer than the source, so consecutive tracks
        // would not join — which is the whole point of asking for gapless.
        assert_eq!(decode_all("tone.mp3", 1024).len(), TONE_FRAMES);
    }

    #[test]
    fn aac_in_mp4_is_trimmed_to_the_source_length() {
        // The MP4 edit list is read and applied: `elst[0].media_time` (1024) is
        // discarded from the head, and the presented length (11025) replaces the
        // container's raw sample count. An AAC track now decodes to exactly what
        // the artist recorded — the same contract MP3 has had since
        // `enable_gapless`, and the reason consecutive leads join cleanly.
        assert_eq!(open("tone.m4a").total_frames(), Some(TONE_FRAMES as u64));

        let duration = open("tone.m4a").duration_seconds().unwrap_or_default();
        assert!(
            (duration - TONE_SECONDS).abs() < 0.01,
            "tone.m4a reported {duration}s for a {TONE_SECONDS}s tone"
        );

        let samples = decode_all("tone.m4a", 1024);
        assert_eq!(samples.len(), TONE_FRAMES, "trimmed to the source length");

        // The priming is gone: the tone starts at the head, within a couple of
        // samples of where the WAV fixture starts, rather than ~1024 frames in.
        let aac_onset = onset(&samples);
        let wav_onset = onset(&decode_all("tone.wav", 1024));
        assert!(
            aac_onset < 64,
            "tone.m4a begins at frame {aac_onset} — the priming was not trimmed"
        );
        assert!(
            aac_onset.abs_diff(wav_onset) <= 8,
            "tone.m4a begins at frame {aac_onset} but tone.wav begins at {wav_onset}"
        );

        // And it is still a tone, not the silence the priming used to hide behind.
        //
        // AAC is lossy and this fixture's encoded output overshoots the source in
        // its onset region (peak ~0.76 against the tone's 0.50 — measured, and
        // ffmpeg's decoder agrees to the sample), so the guarantee here is
        // presence and pitch rather than the exact level. The pitch check is what
        // proves it is a tone, not the noise that used to sit behind 23 ms of
        // untrimmed priming.
        let amplitude = peak(&samples);
        assert!(
            amplitude > TONE_PEAK,
            "tone.m4a peak {amplitude}: the tone must still be there, priming or not"
        );
        let crossings = zero_crossings(&samples);
        assert!(
            crossings.abs_diff(TONE_CROSSINGS) <= 6,
            "tone.m4a crossed zero {crossings} times, expected about {TONE_CROSSINGS}"
        );
    }

    #[test]
    fn aac_in_mp4_without_priming_metadata_is_left_untrimmed() {
        // The conservative half: an MP4 with neither an edit list nor an
        // `iTunSMPB` tag must decode exactly as it did before this reader existed
        // — no invented offset, no panic. `tone-noeditlist.m4a` is `tone.m4a` with
        // its edit list removed.
        assert_eq!(decode_all("tone-noeditlist.m4a", 1024).len(), 12_288);
    }

    #[test]
    fn aac_in_mp4_with_an_itunes_tag_is_trimmed() {
        // The fallback: a muxer that wrote no edit list but did write the iTunes
        // freeform tag. `tone-itunsmpb.m4a` carries delay 1024 and original 11025
        // (verified against ffmpeg's demuxer, which reads the tag), so it trims to
        // the same source length as the edit-list fixture.
        assert_eq!(
            open("tone-itunsmpb.m4a").total_frames(),
            Some(TONE_FRAMES as u64)
        );

        let samples = decode_all("tone-itunsmpb.m4a", 1024);
        assert_eq!(samples.len(), TONE_FRAMES);
        assert!(
            onset(&samples) < 64,
            "the tone must begin at the head, not after the priming"
        );
    }

    #[test]
    fn itunsmpb_value_parsing_reads_only_the_fields_a_trim_needs() {
        // The tag is a whitespace-separated hex run: unused, delay, padding,
        // original, then checksum/unknown fields. Only delay and original matter.
        let value = b" 00000000 00000400 000000EF 0000000000002B11 00000000 00000000";
        assert_eq!(parse_itunsmpb_value(value), Some((1_024, 11_025)));
        // A truncated or non-hex value is not a trim.
        assert_eq!(parse_itunsmpb_value(b" 00000000 00000400"), None);
        assert_eq!(parse_itunsmpb_value(b"garbage"), None);
    }

    // -----------------------------------------------------------------------
    // Content: the bytes are a 440 Hz tone, not noise and not silence
    // -----------------------------------------------------------------------

    #[test]
    fn metadata_is_reported_for_every_format() {
        for name in ALL_FORMATS {
            let decoder = open(name);
            assert_eq!(decoder.sample_rate(), TONE_RATE, "{name} sample rate");
            assert_eq!(decoder.channels(), 1, "{name} channels");
        }
    }

    #[test]
    fn the_decoded_codec_and_source_depth_are_reported() {
        let flac = open("tone.flac");
        assert_eq!(flac.codec(), "flac");
        assert_eq!(flac.bits_per_sample(), Some(16), "FLAC STREAMINFO depth");

        let mp3 = open("tone.mp3");
        assert_eq!(mp3.codec(), "mp3");
        // A lossy source has no meaningful source bit depth; `None` is the
        // honest answer, not a guessed 16.
        assert_eq!(mp3.bits_per_sample(), None);
    }

    #[test]
    fn duration_matches_the_source_where_the_container_is_honest() {
        for name in TRIMMED {
            let duration = open(name).duration_seconds().unwrap_or_default();
            assert!(
                (duration - TONE_SECONDS).abs() < 0.01,
                "{name} reported {duration}s for a {TONE_SECONDS}s tone"
            );
        }
    }

    #[test]
    fn every_trimmed_format_decodes_the_tone_and_not_noise() {
        for name in TRIMMED {
            let samples = decode_all(name, 1024);

            let amplitude = peak(&samples);
            assert!(
                (amplitude - TONE_PEAK).abs() < 0.15,
                "{name} peak {amplitude}, expected about {TONE_PEAK}"
            );

            // Frequency rather than amplitude: a 440 Hz tone crosses zero 220
            // times in 0.25 s. This is what catches "the bytes decoded into
            // noise", which a length check never would. MP3 is lossy, so allow
            // a couple of crossings of dither.
            let crossings = zero_crossings(&samples);
            assert!(
                crossings.abs_diff(TONE_CROSSINGS) <= 3,
                "{name} crossed zero {crossings} times, expected about {TONE_CROSSINGS}"
            );
        }
    }

    // -----------------------------------------------------------------------
    // The pull loop: what the output callback relies on
    // -----------------------------------------------------------------------

    #[test]
    fn read_size_does_not_change_the_output() {
        // A device asks for whatever its buffer holds, so the loop that stitches
        // packets together must be boundary-safe: a 64-frame read and a
        // 4096-frame read have to produce the same samples in the same order.
        for name in ALL_FORMATS {
            assert_eq!(decode_all(name, 64), decode_all(name, 4096), "{name}");
        }
    }

    #[test]
    fn a_buffer_too_small_for_one_frame_consumes_nothing() {
        let mut decoder = open("tone.wav");
        assert_eq!(decoder.decode_into(&mut []).unwrap(), 0);
        // One mono frame fits exactly, and the rest of the track is still ahead.
        assert_eq!(decoder.decode_into(&mut [0.0]).unwrap(), 1);
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let junk: Vec<u8> = (0..4096).map(|i| (i % 251) as u8).collect();
        let error = TrackDecoder::open(bytes_source(junk), None)
            .expect_err("random bytes must not be accepted as audio");
        assert!(
            matches!(error, DecodeError::Unsupported(_)),
            "expected Unsupported, got {error:?}"
        );
    }

    #[test]
    fn a_truncated_stream_ends_cleanly() {
        // Half a WAV: the header still promises 11025 frames. Decoding must stop
        // at the real end of the data and report it as `Ok(0)` — not panic, and
        // not spin.
        let full = std::fs::read(fixture("tone.wav")).unwrap();
        let truncated = full[..full.len() / 2].to_vec();

        let mut decoder = TrackDecoder::open(bytes_source(truncated), Some("wav")).unwrap();
        let mut out = vec![0.0f32; 1024];
        let mut decoded = 0usize;
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            decoded += frames;
        }

        assert!(
            decoded > 0 && decoded < TONE_FRAMES,
            "decoded {decoded} frames from half a file"
        );
    }
    // -----------------------------------------------------------------------
    // Seeking: the position the caller is told must be the position it gets
    // -----------------------------------------------------------------------

    /// A 16-bit mono WAV built here rather than committed, because the seek tests
    /// need a signal whose alignment cannot be faked.
    ///
    /// The committed fixtures are a 440 Hz sine, and 2205 samples of it is
    /// *exactly* 22 cycles — so a seek that is off by 2205 frames still compares
    /// equal to the source, and a sloppy test would pass while the decoder was in
    /// the wrong place. A monotonic ramp has no such coincidences: any
    /// misalignment, however small, shows up as a different value.
    fn ramp_wav_bytes(frames: u16) -> Vec<u8> {
        let frames = frames as usize;
        let mut out = Vec::with_capacity(44 + frames * 2);
        let data_bytes = (frames * 2) as u32;

        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes()); // fmt chunk size
        out.extend_from_slice(&1u16.to_le_bytes()); // PCM
        out.extend_from_slice(&1u16.to_le_bytes()); // mono
        out.extend_from_slice(&44_100u32.to_le_bytes());
        out.extend_from_slice(&88_200u32.to_le_bytes()); // byte rate
        out.extend_from_slice(&2u16.to_le_bytes()); // block align
        out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
        out.extend_from_slice(b"data");
        out.extend_from_slice(&data_bytes.to_le_bytes());

        // −16384..+16384 across the track: negative for the first half, positive
        // for the second, one distinct value per frame.
        for frame in 0..frames {
            let sample = (frame as i32 * 2 - frames as i32 / 2) as i16;
            out.extend_from_slice(&sample.to_le_bytes());
        }
        out
    }

    fn decode_from(bytes: Vec<u8>, extension: &str, chunk_frames: usize) -> Vec<f32> {
        let mut decoder = TrackDecoder::open(bytes_source(bytes), Some(extension)).unwrap();
        let channels = decoder.channels().max(1);
        let mut out = vec![0.0f32; chunk_frames * channels];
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

    /// Decode the rest of a fixture after seeking, plus the frame it landed on.
    fn decode_after_seek(name: &str, seconds: f64, chunk_frames: usize) -> (u64, Vec<f32>) {
        let mut decoder = open(name);
        let position = decoder
            .seek_to_seconds(seconds)
            .unwrap_or_else(|err| panic!("seek {name} to {seconds}: {err}"));
        let channels = decoder.channels().max(1);
        let mut out = vec![0.0f32; chunk_frames * channels];
        let mut samples = Vec::new();
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            samples.extend_from_slice(&out[..frames * channels]);
        }
        (position, samples)
    }

    /// The same, for a WAV supplied as bytes (the ramp).
    fn decode_after_seek_from(bytes: Vec<u8>, seconds: f64) -> (u64, Vec<f32>) {
        let mut decoder = TrackDecoder::open(bytes_source(bytes), Some("wav")).unwrap();
        let position = decoder
            .seek_to_seconds(seconds)
            .unwrap_or_else(|err| panic!("seek to {seconds}: {err}"));
        let channels = decoder.channels().max(1);
        let mut out = vec![0.0f32; 512 * channels];
        let mut samples = Vec::new();
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            samples.extend_from_slice(&out[..frames * channels]);
        }
        (position, samples)
    }

    #[test]
    fn every_format_reports_the_time_base_a_seek_needs() {
        // Pinned because the seek path depends on it: no time base means no way to
        // report where a seek landed (see `seek_to_seconds`). If a future symphonia
        // drops this for a format, this test is the early warning, not a mystery
        // `Unsupported` at runtime.
        for name in ALL_FORMATS {
            let decoder = open(name);
            assert!(
                decoder.time_base.is_some(),
                "{name} must declare a time base to be seekable"
            );
            assert_eq!(decoder.time_base.unwrap().denom, TONE_RATE, "{name}");
        }
    }

    #[test]
    fn seeking_lands_on_the_exact_frame_in_every_format() {
        // 0.05 s, 0.1 s and 0.2 s of a 44.1 kHz track are exactly these frames.
        // Every format must agree: a progress bar that says 2.0 s while the audio
        // is at 1.9 s is the bug this catches.
        for name in ALL_FORMATS {
            for (seconds, expected) in [(0.05, 2_205u64), (0.1, 4_410), (0.2, 8_820)] {
                let mut decoder = open(name);
                assert_eq!(
                    decoder.seek_to_seconds(seconds).unwrap(),
                    expected,
                    "{name} at {seconds}s"
                );
            }
        }
    }

    #[test]
    fn a_seek_is_sample_exact_on_a_signal_that_cannot_fake_it() {
        // The test the ramp exists for. A seek must not just *report* the right
        // frame — everything decoded afterwards must be the source from that
        // frame on, with nothing from before it and nothing skipped over it.
        let bytes = ramp_wav_bytes(TONE_FRAMES as u16);
        let linear = decode_from(bytes.clone(), "wav", 512);
        assert_eq!(linear.len(), TONE_FRAMES);

        for seconds in [0.0, 0.05, 0.1, 0.2, 0.249] {
            let target = (seconds * f64::from(TONE_RATE)).round() as usize;
            let (position, tail) = decode_after_seek_from(bytes.clone(), seconds);
            assert_eq!(
                position as usize, target,
                "the reported position must be the requested frame ({seconds}s)"
            );
            assert_eq!(
                tail,
                &linear[target..],
                "the samples after a seek must be the source from frame {target}"
            );
        }
    }

    #[test]
    fn seeking_mid_track_discards_a_half_consumed_packet() {
        // The packet buffer holds decoded samples that belong to the old
        // position. Reading part of one and then seeking is the case that would
        // leak them if the seek forgot to invalidate the buffer.
        let bytes = ramp_wav_bytes(TONE_FRAMES as u16);
        let linear = decode_from(bytes.clone(), "wav", 512);

        let mut decoder = TrackDecoder::open(bytes_source(bytes), Some("wav")).unwrap();
        let mut scratch = [0.0f32; 3];
        assert_eq!(decoder.decode_into(&mut scratch).unwrap(), 3);

        let position = decoder.seek_to_seconds(0.2).unwrap();
        assert_eq!(position, 8_820);

        let mut out = vec![0.0f32; 512];
        let mut tail = Vec::new();
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            tail.extend_from_slice(&out[..frames]);
        }
        assert_eq!(tail, &linear[8_820..]);
    }

    #[test]
    fn a_seek_leaves_exactly_the_rest_of_the_track() {
        // The frame count after a seek must be the honest remainder, or the
        // gapless rules downstream get a length that is a lie.
        for name in ALL_FORMATS {
            let total = decode_all(name, 1024).len();
            let (position, tail) = decode_after_seek(name, 0.1, 512);
            assert_eq!(position, 4_410, "{name}");
            assert_eq!(
                tail.len(),
                total - 4_410,
                "{name}: expected the remaining {} frames, got {}",
                total - 4_410,
                tail.len()
            );
        }
    }

    #[test]
    fn seeking_past_the_end_lands_at_the_end_in_every_format() {
        // A scrubber clamps to the duration and then seeks there. That must mean
        // "the track is over" — the first cut of this code failed for FLAC and
        // MP4, whose containers refuse to seek to the frame after the last one,
        // while WAV and MP3 accept it. The fix asks for the last frame that
        // exists and discards the gap, so the formats whose containers tell the
        // truth now agree. (AAC/MP4 is the exception, and it is its own test.)
        for name in TRIMMED {
            let total = decode_all(name, 1024).len() as u64;
            let mut decoder = open(name);
            let position = decoder.seek_to_seconds(0.3).unwrap();
            assert_eq!(position, total, "{name} declares {total} frames");

            let mut out = vec![0.0f32; 1024];
            assert_eq!(
                decoder.decode_into(&mut out).unwrap(),
                0,
                "{name}: nothing is left after seeking to the end"
            );
        }
    }

    #[test]
    fn seeking_past_the_end_of_aac_lands_on_the_tracks_real_end() {
        // The seam counterpart of the trim above. Now that the presented length
        // (11025) replaces the container's raw count, "seek past the end" lands
        // exactly at the end of the audio with nothing left to play — the contract
        // every other format already meets, which the untrimmed priming used to
        // make this one 239 frames short of.
        let linear = decode_all("tone.m4a", 1024);
        assert_eq!(linear.len(), TONE_FRAMES);

        let mut decoder = open("tone.m4a");
        assert_eq!(decoder.seek_to_seconds(0.3).unwrap(), TONE_FRAMES as u64);

        let mut out = vec![0.0f32; 1024];
        let mut remaining = 0usize;
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            remaining += frames;
        }
        assert_eq!(remaining, 0);
    }

    #[test]
    fn a_negative_or_nan_seek_means_the_start() {
        // Callers clamp, but a scrubber maths bug must not become a decoder
        // error. Both spellings of "before the start" mean frame zero.
        let bytes = ramp_wav_bytes(TONE_FRAMES as u16);
        let linear = decode_from(bytes.clone(), "wav", 512);

        for seconds in [-1.0, f64::NAN, 0.0] {
            let (position, tail) = decode_after_seek_from(bytes.clone(), seconds);
            assert_eq!(position, 0, "{seconds}");
            assert_eq!(tail, linear, "{seconds}");
        }
    }

    #[test]
    fn seeking_backwards_is_not_a_one_way_trip() {
        let bytes = ramp_wav_bytes(TONE_FRAMES as u16);
        let linear = decode_from(bytes.clone(), "wav", 512);
        let mut decoder = TrackDecoder::open(bytes_source(bytes), Some("wav")).unwrap();

        // Forward, read, back, read: the second read must match the source at the
        // earlier position, not continue from the later one.
        let mut out = vec![0.0f32; 64];
        assert_eq!(decoder.seek_to_seconds(0.2).unwrap(), 8_820);
        assert_eq!(decoder.decode_into(&mut out).unwrap(), 64);
        assert_eq!(decoder.seek_to_seconds(0.05).unwrap(), 2_205);
        assert_eq!(decoder.decode_into(&mut out).unwrap(), 64);
        assert_eq!(out, linear[2_205..2_269]);
    }

    #[test]
    fn the_decoder_reports_where_it_actually_is() {
        // Position is counted, not guessed: it must advance by exactly what was
        // decoded, so a progress bar derived from it cannot drift.
        let bytes = ramp_wav_bytes(TONE_FRAMES as u16);
        let mut decoder = TrackDecoder::open(bytes_source(bytes), Some("wav")).unwrap();

        assert_eq!(decoder.position_frames(), 0);
        assert_eq!(decoder.position_seconds(), 0.0);

        let mut out = vec![0.0f32; 1_000];
        assert_eq!(decoder.decode_into(&mut out).unwrap(), 1_000);
        assert_eq!(decoder.position_frames(), 1_000);
        assert!((decoder.position_seconds() - 1_000.0 / f64::from(TONE_RATE)).abs() < 1e-12);

        assert_eq!(decoder.seek_to_seconds(0.1).unwrap(), 4_410);
        assert_eq!(decoder.position_frames(), 4_410);

        // Decoding to the end lands on the total, not past it.
        let mut rest = vec![0.0f32; 4_096];
        while decoder.decode_into(&mut rest).unwrap() > 0 {}
        assert_eq!(decoder.position_frames(), TONE_FRAMES as u64);
    }

    #[test]
    fn a_lossy_seek_keeps_the_timeline_and_repairs_at_the_seam() {
        // Lossy codecs reconstruct from overlapping frames, so a seek into the
        // middle of a stream has no previous frame to overlap with. The honest
        // statement is per codec, and both halves of it are pinned here.
        //
        // MP3: the timeline is exact and the seam is inaudible — the decoder's
        // own warm-up brings the mismatch under a thousandth of full scale.
        let total = decode_all("tone.mp3", 1024).len();
        let (position, tail) = decode_after_seek("tone.mp3", 0.1, 512);
        assert_eq!(position, 4_410);
        assert_eq!(tail.len(), total - 4_410);
        let linear = decode_all("tone.mp3", 1024);
        let seam = tail[..200]
            .iter()
            .zip(&linear[4_410..4_610])
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            seam < 1e-3,
            "the MP3 seam should be a rounding difference, measured {seam}"
        );
    }

    #[test]
    fn an_aac_seek_lands_on_the_source_not_on_a_ringing_frame() {
        // The seek-side counterpart of the priming trim. AAC reconstructs from
        // overlapping MDCT frames, so a naive jump leaves the first packet with no
        // predecessor to overlap-add with and its whole output rings — measured,
        // it *overshoots* the source (peak 0.87 against the tone's 0.50), which is
        // exactly the click a seek can cause.
        //
        // The decoder now asks the container for a position one codec frame
        // earlier, so the ringing packet falls inside the gap the accurate seek
        // already discards and the first played sample is the source's. Both the
        // report and the samples are pinned: the timeline is still exactly 4410,
        // and the tail is now bit-exact from the first sample rather than from one
        // frame in.
        let (position, tail) = decode_after_seek("tone.m4a", 0.1, 512);
        assert_eq!(position, 4_410);

        let linear = decode_all("tone.m4a", 1024);
        assert_eq!(tail.len(), linear.len() - 4_410);

        let transient = peak(&tail[..768]);
        assert!(
            transient <= TONE_PEAK + 0.01,
            "an AAC seek must not play a ringing frame: peak {transient} vs the tone's {TONE_PEAK}"
        );

        assert_eq!(
            tail,
            linear[4_410..],
            "an AAC seek must be sample-exact from the requested frame"
        );
    }

    #[test]
    fn time_base_conversion_round_trips() {
        // The two conversions the seek path is built on. `1/rate` is the scale
        // every fixture declares (and the common case); the second is a scale
        // with neither a unit numerator nor a rate denominator, which is what a
        // container with its own clock would use.
        let rate = 44_100u32;
        let frames_per_second = TimeBase::new(1, rate);
        assert_eq!(seconds_to_ts(4_410, frames_per_second, rate), 4_410);
        assert_eq!(ts_to_frames(4_410, frames_per_second, rate), 4_410);

        let milliseconds = TimeBase::new(1, 1_000);
        assert_eq!(seconds_to_ts(4_410, milliseconds, rate), 100);
        assert_eq!(ts_to_frames(100, milliseconds, rate), 4_410);

        // A 90 kHz MPEG-style clock: 2 seconds is 180 000 ticks.
        let mpeg_clock = TimeBase::new(1, 90_000);
        assert_eq!(seconds_to_ts(2 * rate as u64, mpeg_clock, rate), 180_000);
        assert_eq!(ts_to_frames(180_000, mpeg_clock, rate), 2 * rate as u64);
    }
}
