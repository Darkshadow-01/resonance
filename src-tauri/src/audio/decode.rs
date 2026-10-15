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
//! **Not here yet:** seeking (lands with the ring buffer in the next slice) and
//! Opus — symphonia has no Opus decoder, so an Opus transcode is the one format
//! this engine cannot play, and that limit is recorded in ADR-0005 rather than
//! implied away.

use std::fmt;
use std::path::Path;

use symphonia::core::audio::{AudioBufferRef, Channels, SampleBuffer, SignalSpec};
use symphonia::core::codecs::{Decoder as SymphoniaDecoder, DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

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
}
