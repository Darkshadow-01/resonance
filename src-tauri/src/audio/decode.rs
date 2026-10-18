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
//! reports is the frame count the source had. **AAC in MP4 is the exception,
//! measured and pinned by a test:** that container carries no delay/padding for
//! symphonia to read, so nothing is trimmed and roughly 23 ms of priming samples
//! land at the head of the track. The limit is recorded in ADR-0005 and fixed by
//! a later slice that parses the MP4 boxes — not by loosening this one.
//!
//! **Seeking is a decoder operation, not a buffer trick.** [`TrackDecoder::seek_to_seconds`]
//! asks the container to jump and then decodes and discards the frames between
//! where the container landed and where the caller asked to be, so the position
//! afterwards is measured rather than assumed. On a networked source the jump is
//! what turns into an HTTP range request — see [`super::source`].
//!
//! **Not here yet:** Opus — symphonia has no Opus decoder, so an Opus transcode
//! is the one format this engine cannot play, and that limit is recorded in
//! ADR-0005 rather than implied away.

use std::fmt;
use std::path::Path;

use symphonia::core::audio::{AudioBufferRef, Channels, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{Decoder as SymphoniaDecoder, DecoderOptions, CODEC_TYPE_NULL};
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

/// One decoded audio track, pulled on demand.
pub struct TrackDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn SymphoniaDecoder>,
    track_id: u32,
    sample_rate: u32,
    channels: usize,
    total_frames: Option<u64>,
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
        source: Box<dyn MediaSource>,
        extension: Option<&str>,
    ) -> Result<Self, DecodeError> {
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
                // metadata exists: MP4/AAC carries none, which is why that case
                // is pinned as a known limit in the tests below.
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
            total_frames: params.n_frames,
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

    /// Total frames, when the container declares it.
    ///
    /// Lossless containers (FLAC, WAV) always do; a stream served over HTTP
    /// without a length may not, which is why this is an `Option` rather than a
    /// number the engine would have to invent.
    pub fn total_frames(&self) -> Option<u64> {
        self.total_frames
    }

    /// Track length in seconds, when the container declares a frame count.
    pub fn duration_seconds(&self) -> Option<f64> {
        let frames = self.total_frames? as f64;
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
        let mut target_frames = (seconds * f64::from(rate)).round() as u64;
        if let Some(total) = self.total_frames {
            target_frames = target_frames.min(total);
        }

        let actual_frames = match self.time_base {
            Some(base) => {
                // Ask for a frame that exists. Some containers (FLAC, MP4) refuse
                // a seek to the frame *after* the last one, while others (WAV,
                // MP3) accept it happily — so asking for `total` would make
                // "seek past the end" work for two formats and fail for two.
                // Asking for the last frame instead, then discarding the one
                // frame between it and the target, lands everyone at the end.
                let seek_frames = match self.total_frames {
                    Some(total) if total > 0 && target_frames >= total => total - 1,
                    _ => target_frames,
                };
                let ts = seconds_to_ts(seek_frames, base, rate);
                let seeked = self.format.seek(
                    SeekMode::Accurate,
                    SeekTo::TimeStamp {
                        ts,
                        track_id: self.track_id,
                    },
                )?;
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
        self.position_frames = actual_frames;

        // Decode the gap between the container's landing point and the request.
        // An accurate seek only guarantees the packet *containing* the target, so
        // this loop is what makes the position a measurement.
        let mut remaining = target_frames.saturating_sub(actual_frames);
        let channels = self.channels.max(1);
        let mut scratch = vec![0.0f32; 4096 * channels];
        while remaining > 0 {
            let want = remaining.min(4096) as usize;
            let frames = self.decode_into(&mut scratch[..want * channels])?;
            if frames == 0 {
                break;
            }
            remaining -= frames as u64;
        }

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
        let max_frames = out.len() / frame_len;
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
    /// Formats that decode to exactly the source tone — everything except the
    /// AAC/MP4 case pinned by its own test below.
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
    fn aac_in_mp4_carries_untrimmed_priming_frames() {
        // A measured limit, pinned so it cannot change silently.
        //
        // Unlike MP3, symphonia reads nothing from this container: it reports
        // `delay: None, padding: None`, so `enable_gapless` has no numbers to
        // trim with and the decoder returns the encoder's whole output —
        // 12 × 1024 frames instead of the source's 11025. The extra 1263 frames
        // sit at the head (the tone does not begin until roughly frame 1025) and
        // at the tail.
        //
        // What that costs, so nobody has to rediscover it: about 23 ms of extra
        // samples at the start of every AAC track, so consecutive AAC tracks do
        // not join cleanly, and a duration the UI overstates (the container
        // declares 12049 frames for a 11025-frame source). Fixing it means
        // parsing the MP4 gapless metadata here, which is its own slice, not a
        // tweak to this one. If this test fails because the numbers got
        // *better*, that slice landed — update it and the note in ADR-0005.
        assert_eq!(open("tone.m4a").total_frames(), Some(12_049));

        let samples = decode_all("tone.m4a", 1024);
        assert_eq!(samples.len(), 12_288);
        assert!(
            peak(&samples) > 0.4,
            "the tone itself must still be in there, priming or not"
        );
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
    fn seeking_past_the_end_of_aac_lands_on_the_containers_end_not_the_audios() {
        // The same under-declaration as the priming test above, seen from the
        // seek side: MP4 says this track is 12049 frames long while the decoder
        // produces 12288 (the untrimmed priming and padding). So clamping to the
        // container's idea of the end leaves 239 frames of real audio to play —
        // "seek to the end" is honest about what MP4 declares and 5 ms short of
        // the actual end. Pinned together with the priming limit because one
        // slice (parsing the MP4 boxes) fixes both.
        let linear = decode_all("tone.m4a", 1024);
        assert_eq!(linear.len(), 12_288);

        let mut decoder = open("tone.m4a");
        assert_eq!(decoder.seek_to_seconds(0.3).unwrap(), 12_049);

        let mut out = vec![0.0f32; 1024];
        let mut remaining = 0usize;
        loop {
            let frames = decoder.decode_into(&mut out).unwrap();
            if frames == 0 {
                break;
            }
            remaining += frames;
        }
        assert_eq!(remaining, 12_288 - 12_049);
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
    fn an_aac_seek_carries_one_warm_up_frame() {
        // AAC's document here is a *measured limit*, like the priming frames above
        // — the numbers come from this fixture and are pinned so they cannot drift
        // silently.
        //
        // After seeking to 4410, the timeline is right (the tail is 7878 frames,
        // the remainder of 12288) but the first ~768 samples are not the source's:
        // the decoder has no previous frame to overlap-add with, so it rings, and
        // the ringing *overshoots* the recording — peak 0.61 against the tone's
        // 0.50, which is exactly the click risk a seek can cause on AAC.
        //
        // From one AAC frame in (1024 samples) the output is bit-exact. So the
        // fix for a player is to discard that first frame after an AAC seek, not
        // to distrust the position: this test is what a later slice will rewrite
        // when it does.
        let (position, tail) = decode_after_seek("tone.m4a", 0.1, 512);
        assert_eq!(position, 4_410);

        let linear = decode_all("tone.m4a", 1024);
        assert_eq!(tail.len(), linear.len() - 4_410);

        let transient = peak(&tail[..768]);
        assert!(
            transient > TONE_PEAK,
            "the warm-up overshoots the source ({transient} vs {TONE_PEAK}); if it              no longer does, the limit changed and this test should say so"
        );

        let settled: Vec<f32> = tail[1_024..3_024].to_vec();
        assert_eq!(
            settled,
            linear[4_410 + 1_024..4_410 + 3_024],
            "an AAC seek must be bit-exact once the warm-up frame has passed"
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
