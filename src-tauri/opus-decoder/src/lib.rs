//! Pure-Rust Symphonia [`Decoder`] adapter for Opus audio streams (ADR-0013).
//!
//! Isolated in its own workspace crate parallel to `resonance-android-context`
//! so dependency churn stays outside `resonance-core`, while keeping
//! `#![forbid(unsafe_code)]`, MIT/Apache-2.0 licence compatibility, and zero
//! C/CMake build requirements across Linux, macOS, Windows, and Android NDK.

use std::borrow::Cow;

use opus_decoder::OpusDecoder;
use symphonia_core::audio::{AudioBuffer, AudioBufferRef, Channels, Signal, SignalSpec};
use symphonia_core::codecs::{
    CodecDescriptor, CodecParameters, Decoder, DecoderOptions, FinalizeResult, CODEC_TYPE_OPUS,
};
use symphonia_core::errors::{
    unsupported_error, Error as SymphoniaError, Result as SymphoniaResult,
};
use symphonia_core::formats::Packet;
use symphonia_core::support_codec;

/// Maximum Opus frame duration (120 ms) at the canonical 48 kHz Opus clock.
const MAX_OPUS_FRAMES: usize = 5_760;

/// Opus standard output sample rate (RFC 6716 / RFC 7845).
pub const OPUS_SAMPLE_RATE: u32 = 48_000;

/// Recommended seek pre-roll (80 ms at 48 kHz, RFC 7845 §4.2).
pub const OPUS_SEEK_PRE_ROLL_FRAMES: u64 = 3_840;

/// Parsed RFC 7845 `OpusHead` identification header.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpusHead {
    pub channels: usize,
    pub pre_skip: u64,
    pub output_gain_linear: f32,
}

/// Parse an RFC 7845 `OpusHead` block from Symphonia `CodecParameters::extra_data`.
///
/// Returns `None` if `extra_data` does not begin with `"OpusHead"` or is shorter
/// than the 19-byte mandatory header.
pub fn parse_opus_head(extra_data: &[u8]) -> Option<OpusHead> {
    if extra_data.len() < 19 || &extra_data[..8] != b"OpusHead" {
        return None;
    }
    let channels = usize::from(extra_data[9]);
    let pre_skip = u64::from(u16::from_le_bytes([extra_data[10], extra_data[11]]));
    let gain_q7_8 = i16::from_le_bytes([extra_data[16], extra_data[17]]);
    let gain_db = f32::from(gain_q7_8) / 256.0;
    let output_gain_linear = 10f32.powf(gain_db / 20.0);
    Some(OpusHead {
        channels,
        pre_skip,
        output_gain_linear,
    })
}

/// Pure-Rust Symphonia [`Decoder`] wrapping `opus_decoder::OpusDecoder`.
pub struct OpusSymphoniaDecoder {
    inner: OpusDecoder,
    params: CodecParameters,
    buf: AudioBuffer<f32>,
    pcm: Vec<f32>,
    channels: usize,
    output_gain: f32,
}

impl Decoder for OpusSymphoniaDecoder {
    fn try_new(params: &CodecParameters, _options: &DecoderOptions) -> SymphoniaResult<Self> {
        if params.codec != CODEC_TYPE_OPUS {
            return unsupported_error("opus: unsupported codec");
        }

        let head = params.extra_data.as_deref().and_then(parse_opus_head);
        let channels = head
            .map(|h| h.channels)
            .filter(|&c| c > 0)
            .or_else(|| params.channels.map(|layout| layout.count()))
            .unwrap_or(2);

        if channels == 0 || channels > 2 {
            return unsupported_error(
                "opus: multichannel (>2ch) streams require server stereo transcode",
            );
        }

        let channel_layout = if channels == 1 {
            Channels::FRONT_LEFT
        } else {
            Channels::FRONT_LEFT | Channels::FRONT_RIGHT
        };

        let inner = OpusDecoder::new(OPUS_SAMPLE_RATE, channels)
            .map_err(|_| SymphoniaError::DecodeError("opus: failed to initialize decoder"))?;

        let mut normalized_params = params.clone();
        normalized_params
            .with_sample_rate(OPUS_SAMPLE_RATE)
            .with_channels(channel_layout);

        let spec = SignalSpec::new(OPUS_SAMPLE_RATE, channel_layout);
        let buf = AudioBuffer::new(MAX_OPUS_FRAMES as u64, spec);
        let pcm = vec![0.0f32; MAX_OPUS_FRAMES * channels];

        Ok(Self {
            inner,
            params: normalized_params,
            buf,
            pcm,
            channels,
            output_gain: head.map_or(1.0, |h| h.output_gain_linear),
        })
    }

    fn supported_codecs() -> &'static [CodecDescriptor] {
        &[support_codec!(
            CODEC_TYPE_OPUS,
            "opus",
            "Opus (RFC 6716 / RFC 7845)"
        )]
    }

    fn reset(&mut self) {
        if let Ok(fresh) = OpusDecoder::new(OPUS_SAMPLE_RATE, self.channels) {
            self.inner = fresh;
        }
        self.buf.clear();
    }

    fn codec_params(&self) -> &CodecParameters {
        &self.params
    }

    fn decode(&mut self, packet: &Packet) -> SymphoniaResult<AudioBufferRef<'_>> {
        let frames = self
            .inner
            .decode_float(packet.buf(), &mut self.pcm, false)
            .map_err(|_| SymphoniaError::DecodeError("opus: invalid or corrupted packet"))?;

        self.buf.clear();
        if frames > 0 {
            let clamped = frames.min(MAX_OPUS_FRAMES);
            self.buf.render_reserved(Some(clamped));
            let gain = self.output_gain;
            for ch in 0..self.channels {
                let dst = self.buf.chan_mut(ch);
                for (i, sample) in dst[..clamped].iter_mut().enumerate() {
                    *sample = self.pcm[i * self.channels + ch] * gain;
                }
            }
        }

        Ok(AudioBufferRef::F32(Cow::Borrowed(&self.buf)))
    }

    fn finalize(&mut self) -> FinalizeResult {
        FinalizeResult::default()
    }

    fn last_decoded(&self) -> AudioBufferRef<'_> {
        AudioBufferRef::F32(Cow::Borrowed(&self.buf))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    fn build_opus_head(channels: u8, pre_skip: u16, output_gain_q7_8: i16) -> Vec<u8> {
        let mut head = Vec::with_capacity(19);
        head.extend_from_slice(b"OpusHead");
        head.push(1); // version
        head.push(channels);
        head.extend_from_slice(&pre_skip.to_le_bytes());
        head.extend_from_slice(&48_000u32.to_le_bytes());
        head.extend_from_slice(&output_gain_q7_8.to_le_bytes());
        head.push(0); // mapping family 0
        head
    }

    #[test]
    fn parses_rfc_7845_opus_head() {
        let raw = build_opus_head(2, 312, -256); // -1.0 dB
        let parsed = parse_opus_head(&raw).unwrap();
        assert_eq!(parsed.channels, 2);
        assert_eq!(parsed.pre_skip, 312);
        let expected_gain = 10f32.powf(-1.0 / 20.0);
        assert!((parsed.output_gain_linear - expected_gain).abs() < 1e-6);
    }

    #[test]
    fn rejects_non_opus_codec_and_multichannel_streams() {
        let mut bad_codec = CodecParameters::new();
        bad_codec.for_codec(symphonia_core::codecs::CODEC_TYPE_NULL);
        assert!(OpusSymphoniaDecoder::try_new(&bad_codec, &DecoderOptions::default()).is_err());

        let mut surround = CodecParameters::new();
        surround
            .for_codec(CODEC_TYPE_OPUS)
            .with_extra_data(build_opus_head(6, 312, 0).into_boxed_slice());
        assert!(OpusSymphoniaDecoder::try_new(&surround, &DecoderOptions::default()).is_err());
    }

    #[test]
    fn initializes_stereo_decoder_with_48k_spec() {
        let mut params = CodecParameters::new();
        params
            .for_codec(CODEC_TYPE_OPUS)
            .with_extra_data(build_opus_head(2, 312, 0).into_boxed_slice());
        let decoder = OpusSymphoniaDecoder::try_new(&params, &DecoderOptions::default()).unwrap();
        assert_eq!(decoder.codec_params().sample_rate, Some(48_000));
        assert_eq!(
            decoder.codec_params().channels,
            Some(Channels::FRONT_LEFT | Channels::FRONT_RIGHT)
        );
    }
}
