use crate::source::ByteSource;
use resonance_domain::{AppError, AppResult, ErrorCode, SeekCapability};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CodecRegistry, Decoder, DecoderOptions, CODEC_TYPE_OPUS};
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

#[derive(Debug, Clone)]
pub struct DecodedStreamInfo {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub duration_frames: Option<u64>,
    /// Encoder delay (frames) stripped at start for gapless playback (LAME/MP4 elst/Opus pre-skip).
    pub encoder_delay_frames: u64,
    /// Trailing padding frames stripped at EOF for gapless stitching.
    pub encoder_padding_frames: u64,
}

pub struct TrackDecoder {
    format: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    pub info: DecodedStreamInfo,
    seek_capability: SeekCapability,
    sample_buf: Option<SampleBuffer<f32>>,
    position_frames: u64,
    start_trim_remaining: u64,
    trim_to_duration: bool,
}

impl TrackDecoder {
    pub fn open(source: Box<dyn ByteSource>, hint_ext: Option<&str>) -> AppResult<Self> {
        let seek_capability = source.seek_capability();
        let mss = MediaSourceStream::new(Box::new(ByteSourceAdapter(source)), Default::default());
        let mut hint = Hint::new();
        if let Some(ext) = hint_ext {
            hint.with_extension(ext);
        }

        let probed = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .map_err(|e| {
                AppError::new(
                    ErrorCode::UnsupportedCodec,
                    format!("probe failed: {e}"),
                    false,
                )
            })?;

        let format = probed.format;
        let track = format.default_track().ok_or_else(|| {
            AppError::new(
                ErrorCode::UnsupportedCodec,
                "no playable audio track",
                false,
            )
        })?;

        let track_id = track.id;
        let params = track.codec_params.clone();
        let sample_rate_hz = params.sample_rate.unwrap_or(44_100);
        let channels = params.channels.map(|c| c.count() as u16).unwrap_or(2);
        let encoder_delay_frames = params.delay.unwrap_or(0) as u64;
        let encoder_padding_frames = params.padding.unwrap_or(0) as u64;
        let duration_frames = params.n_frames.map(|frames| {
            if params.codec == CODEC_TYPE_OPUS {
                frames.saturating_sub(encoder_delay_frames)
            } else {
                frames
            }
        });

        let mut codecs = CodecRegistry::new();
        symphonia::default::register_enabled_codecs(&mut codecs);
        codecs.register_all::<crate::opus::OpusDecoder>();
        let decoder = codecs
            .make(&params, &DecoderOptions::default())
            .map_err(|e| {
                AppError::new(
                    ErrorCode::UnsupportedCodec,
                    format!("decoder failed: {e}"),
                    false,
                )
            })?;

        Ok(Self {
            format,
            decoder,
            track_id,
            info: DecodedStreamInfo {
                sample_rate_hz,
                channels,
                duration_frames,
                encoder_delay_frames,
                encoder_padding_frames,
            },
            seek_capability,
            sample_buf: None,
            position_frames: 0,
            start_trim_remaining: encoder_delay_frames,
            trim_to_duration: params.codec == CODEC_TYPE_OPUS || encoder_padding_frames > 0,
        })
    }

    /// `TranscodeOffset` streams are restarted at `timeOffset` by the control plane;
    /// their sliced decoder timeline is not seeked directly.
    pub fn can_decoder_seek(&self) -> bool {
        !matches!(self.seek_capability, SeekCapability::TranscodeOffset)
    }

    /// Decodes the next packet into interleaved `f32` samples appended to `out`.
    /// Returns `Ok(false)` on clean EOF.
    pub fn decode_next(&mut self, out: &mut Vec<f32>) -> AppResult<bool> {
        loop {
            let packet = match self.format.next_packet() {
                Ok(p) => p,
                Err(SymphoniaError::IoError(ref e))
                    if e.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    return Ok(false);
                }
                Err(SymphoniaError::ResetRequired) => {
                    self.decoder.reset();
                    continue;
                }
                Err(e) => {
                    return Err(AppError::new(
                        ErrorCode::AudioOutput,
                        format!("demux error: {e}"),
                        true,
                    ));
                }
            };

            if packet.track_id() != self.track_id {
                continue;
            }

            let decoded = self.decoder.decode(&packet).map_err(|e| {
                AppError::new(ErrorCode::AudioOutput, format!("decode error: {e}"), true)
            })?;

            let spec = *decoded.spec();
            let buf = self
                .sample_buf
                .get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
            buf.copy_interleaved_ref(decoded);
            let samples = buf.samples();
            let ch = self.info.channels.max(1) as usize;
            let frames = samples.len() / ch;

            // Trim encoder delay at track start and trailing padding at EOF for exact gapless playback.
            let mut start_frame = 0usize;
            if self.start_trim_remaining > 0 {
                let remaining_delay = self.start_trim_remaining as usize;
                start_frame = remaining_delay.min(frames);
                self.start_trim_remaining -= start_frame as u64;
            }
            let available = frames - start_frame;
            let mut take = available;
            if self.trim_to_duration {
                if let Some(total) = self.info.duration_frames {
                    let remaining_total = total.saturating_sub(self.position_frames) as usize;
                    take = take.min(remaining_total);
                }
            }
            if take > 0 {
                let start_sample = start_frame * ch;
                out.extend_from_slice(&samples[start_sample..start_sample + take * ch]);
                self.position_frames += take as u64;
            }
            return Ok(true);
        }
    }

    pub fn seek_ms(&mut self, target_ms: u64) -> AppResult<()> {
        let secs = target_ms / 1_000;
        let frac = (target_ms % 1_000) as f64 / 1_000.0;
        self.format
            .seek(
                SeekMode::Accurate,
                SeekTo::Time {
                    time: Time::new(secs, frac),
                    track_id: Some(self.track_id),
                },
            )
            .map_err(|e| {
                AppError::new(ErrorCode::AudioOutput, format!("seek failed: {e}"), true)
            })?;
        self.decoder.reset();
        self.start_trim_remaining = 0;
        self.position_frames = (target_ms * self.info.sample_rate_hz as u64) / 1_000;
        Ok(())
    }
}

struct ByteSourceAdapter(Box<dyn ByteSource>);

impl std::io::Read for ByteSourceAdapter {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.read(buf)
    }
}

impl std::io::Seek for ByteSourceAdapter {
    fn seek(&mut self, pos: std::io::SeekFrom) -> std::io::Result<u64> {
        self.0.seek(pos)
    }
}

impl symphonia::core::io::MediaSource for ByteSourceAdapter {
    fn is_seekable(&self) -> bool {
        !matches!(
            self.0.seek_capability(),
            resonance_domain::SeekCapability::TranscodeOffset
        )
    }

    fn byte_len(&self) -> Option<u64> {
        self.0.byte_len()
    }
}
