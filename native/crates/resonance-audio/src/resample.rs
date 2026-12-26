use resonance_domain::{AppError, AppResult, ErrorCode};
use rubato::{
    Resampler, SincFixedIn, SincInterpolationParameters, SincInterpolationType, WindowFunction,
};

/// Resampler wrapper that is strictly bypassed whenever `src_rate_hz == dst_rate_hz`.
/// Keeps audio bit-transparent on DACs that match the track's native sample rate.
pub struct OptionalResampler {
    src_rate_hz: u32,
    dst_rate_hz: u32,
    channels: usize,
    inner: Option<SincFixedIn<f32>>,
    in_planar: Vec<Vec<f32>>,
    out_planar: Vec<Vec<f32>>,
    chunk_frames: usize,
}

impl OptionalResampler {
    pub fn new(src_rate_hz: u32, dst_rate_hz: u32, channels: usize) -> AppResult<Self> {
        let ch = channels.max(1);
        if src_rate_hz == dst_rate_hz || src_rate_hz == 0 || dst_rate_hz == 0 {
            return Ok(Self {
                src_rate_hz,
                dst_rate_hz,
                channels: ch,
                inner: None,
                in_planar: Vec::new(),
                out_planar: Vec::new(),
                chunk_frames: 0,
            });
        }

        let ratio = dst_rate_hz as f64 / src_rate_hz as f64;
        let params = SincInterpolationParameters {
            sinc_len: 128,
            f_cutoff: 0.95,
            interpolation: SincInterpolationType::Linear,
            oversampling_factor: 128,
            window: WindowFunction::BlackmanHarris2,
        };
        let chunk_frames = 1024;
        let resampler = SincFixedIn::<f32>::new(ratio, 1.0, params, chunk_frames, ch)
            .map_err(|e| AppError::new(ErrorCode::AudioOutput, format!("resampler init: {e}"), false))?;

        let out_frames = resampler.output_frames_max();
        Ok(Self {
            src_rate_hz,
            dst_rate_hz,
            channels: ch,
            inner: Some(resampler),
            in_planar: vec![Vec::with_capacity(chunk_frames); ch],
            out_planar: vec![vec![0.0; out_frames]; ch],
            chunk_frames,
        })
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.inner.is_some()
    }

    #[inline]
    pub fn src_rate_hz(&self) -> u32 {
        self.src_rate_hz
    }

    #[inline]
    pub fn dst_rate_hz(&self) -> u32 {
        self.dst_rate_hz
    }

    /// Processes interleaved `f32` PCM into `out`. When bypassed, copies input straight through.
    pub fn process_interleaved(&mut self, input: &[f32], out: &mut Vec<f32>) -> AppResult<()> {
        let Some(resampler) = self.inner.as_mut() else {
            out.extend_from_slice(input);
            return Ok(());
        };

        let ch = self.channels;
        let total_frames = input.len() / ch;
        let mut cursor = 0usize;

        while cursor + self.chunk_frames <= total_frames {
            for c in 0..ch {
                self.in_planar[c].clear();
                for f in 0..self.chunk_frames {
                    self.in_planar[c].push(input[(cursor + f) * ch + c]);
                }
            }
            let (_, out_len) = resampler
                .process_into_buffer(&self.in_planar, &mut self.out_planar, None)
                .map_err(|e| AppError::new(ErrorCode::AudioOutput, format!("resample err: {e}"), true))?;
            for f in 0..out_len {
                for c in 0..ch {
                    out.push(self.out_planar[c][f]);
                }
            }
            cursor += self.chunk_frames;
        }

        // Tail frames below one chunk pass through only if final flush is requested later;
        // production worker carries remainder across packets to preserve phase continuity.
        Ok(())
    }

    pub fn reset(&mut self) {
        if let Some(resampler) = self.inner.as_mut() {
            resampler.reset();
        }
    }
}
