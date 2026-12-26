use opus_decoder::OpusDecoder as InnerOpusDecoder;
use symphonia::core::audio::{AudioBuffer, AudioBufferRef, AsAudioBufferRef, Signal, SignalSpec};
use symphonia::core::codecs::{
    CodecDescriptor, CodecParameters, Decoder, DecoderOptions, FinalizeResult, CODEC_TYPE_OPUS,
};
use symphonia::core::errors::{decode_error, unsupported_error, Result};
use symphonia::core::formats::Packet;
use symphonia::core::sample::SampleFormat;

/// Thin Symphonia `Decoder` adapter around the pure-Rust `opus-decoder` crate.
/// Opus always decodes at 48 kHz internally; gapless delay/padding trimming is
/// handled by `TrackDecoder` from codec parameters and packet duration metadata.
pub struct OpusDecoder {
    decoder: InnerOpusDecoder,
    params: CodecParameters,
    buf: AudioBuffer<f32>,
    scratch: Vec<f32>,
    channels: usize,
}

impl OpusDecoder {
    const SAMPLE_RATE: u32 = 48_000;

    fn decode_inner(&mut self, packet: &Packet) -> Result<()> {
        self.buf.clear();
        let frames = match self
            .decoder
            .decode_float(packet.buf(), &mut self.scratch, false)
        {
            Ok(frames) => frames,
            Err(_) => return decode_error("opus: packet decode failed"),
        };
        if frames > self.buf.capacity() {
            return decode_error("opus: decoded frame exceeds buffer capacity");
        }
        self.buf.render_reserved(Some(frames));
        for c in 0..self.channels {
            let plane = self.buf.chan_mut(c);
            for (f, dst) in plane.iter_mut().enumerate() {
                *dst = self.scratch[f * self.channels + c];
            }
        }
        Ok(())
    }
}

impl Decoder for OpusDecoder {
    fn try_new(params: &CodecParameters, _options: &DecoderOptions) -> Result<Self> {
        if params.codec != CODEC_TYPE_OPUS {
            return unsupported_error("opus: invalid codec type");
        }
        let channels = params.channels.map(|c| c.count()).unwrap_or(0);
        if channels == 0 || channels > 2 {
            return unsupported_error("opus: unsupported channel layout");
        }
        let mut normalized = params.clone();
        normalized.with_sample_rate(Self::SAMPLE_RATE);
        normalized.with_sample_format(SampleFormat::F32);
        let decoder = match InnerOpusDecoder::new(Self::SAMPLE_RATE, channels) {
            Ok(decoder) => decoder,
            Err(_) => return unsupported_error("opus: decoder initialization failed"),
        };
        let max_frames = decoder.max_frame_size_per_channel();
        let spec = SignalSpec::new(Self::SAMPLE_RATE, normalized.channels.unwrap_or_default());
        Ok(Self {
            decoder,
            params: normalized,
            buf: AudioBuffer::new(max_frames as u64, spec),
            scratch: vec![0.0_f32; max_frames * channels],
            channels,
        })
    }

    fn supported_codecs() -> &'static [CodecDescriptor] {
        static CODECS: [CodecDescriptor; 1] = [CodecDescriptor {
            codec: CODEC_TYPE_OPUS,
            short_name: "opus",
            long_name: "Opus",
            inst_func: make_decoder,
        }];
        &CODECS
    }

    fn reset(&mut self) {
        self.decoder.reset();
        self.buf.clear();
    }

    fn codec_params(&self) -> &CodecParameters {
        &self.params
    }

    fn decode(&mut self, packet: &Packet) -> Result<AudioBufferRef<'_>> {
        if let Err(err) = self.decode_inner(packet) {
            self.buf.clear();
            Err(err)
        } else {
            Ok(self.buf.as_audio_buffer_ref())
        }
    }

    fn finalize(&mut self) -> FinalizeResult {
        Default::default()
    }

    fn last_decoded(&self) -> AudioBufferRef<'_> {
        self.buf.as_audio_buffer_ref()
    }
}

fn make_decoder(
    params: &CodecParameters,
    options: &DecoderOptions,
) -> Result<Box<dyn Decoder>> {
    Ok(Box::new(OpusDecoder::try_new(params, options)?))
}
