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
    pending: Vec<f32>,
    total_input_frames: u64,
    emitted_frames: u64,
    delay_remaining: usize,
    flushed: bool,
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
                pending: Vec::new(),
                total_input_frames: 0,
                emitted_frames: 0,
                delay_remaining: 0,
                flushed: false,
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
        let resampler =
            SincFixedIn::<f32>::new(ratio, 1.0, params, chunk_frames, ch).map_err(|e| {
                AppError::new(
                    ErrorCode::AudioOutput,
                    format!("resampler init: {e}"),
                    false,
                )
            })?;

        let out_frames = resampler.output_frames_max();
        let delay_remaining = resampler.output_delay();
        Ok(Self {
            src_rate_hz,
            dst_rate_hz,
            channels: ch,
            inner: Some(resampler),
            in_planar: vec![Vec::with_capacity(chunk_frames); ch],
            out_planar: vec![vec![0.0; out_frames]; ch],
            chunk_frames,
            pending: Vec::with_capacity(chunk_frames * ch),
            total_input_frames: 0,
            emitted_frames: 0,
            delay_remaining,
            flushed: false,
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
        if self.inner.is_none() {
            out.extend_from_slice(input);
            return Ok(());
        }

        let ch = self.channels;
        let input_frames = input.len() / ch;
        if input_frames == 0 {
            return Ok(());
        }
        self.total_input_frames += input_frames as u64;
        self.pending.extend_from_slice(&input[..input_frames * ch]);

        while self.pending.len() >= self.chunk_frames * ch {
            self.process_full_chunk(out, None)?;
        }
        Ok(())
    }

    /// Flushes buffered input and resampler latency at end of stream. Safe to call once.
    pub fn flush_interleaved(&mut self, out: &mut Vec<f32>) -> AppResult<()> {
        if self.inner.is_none() || self.flushed {
            return Ok(());
        }
        self.flushed = true;

        let ch = self.channels;
        let target_frames = ((u128::from(self.total_input_frames) * u128::from(self.dst_rate_hz)
            + u128::from(self.src_rate_hz / 2))
            / u128::from(self.src_rate_hz)) as u64;

        if !self.pending.is_empty() {
            let remaining_frames = self.pending.len() / ch;
            for c in 0..ch {
                self.in_planar[c].clear();
                for f in 0..remaining_frames {
                    self.in_planar[c].push(self.pending[f * ch + c]);
                }
            }
            self.pending.clear();
            let Some(resampler) = self.inner.as_mut() else {
                return Ok(());
            };
            let (_, out_len) = resampler
                .process_partial_into_buffer(Some(&self.in_planar), &mut self.out_planar, None)
                .map_err(|e| {
                    AppError::new(
                        ErrorCode::AudioOutput,
                        format!("resample flush err: {e}"),
                        true,
                    )
                })?;
            self.append_output(out, out_len, Some(target_frames));
        }

        let mut guard = 0usize;
        while self.emitted_frames < target_frames && guard < 64 {
            guard += 1;
            let Some(resampler) = self.inner.as_mut() else {
                return Ok(());
            };
            let none_input: Option<&[Vec<f32>]> = None;
            let (_, out_len) = resampler
                .process_partial_into_buffer(none_input, &mut self.out_planar, None)
                .map_err(|e| {
                    AppError::new(
                        ErrorCode::AudioOutput,
                        format!("resample flush err: {e}"),
                        true,
                    )
                })?;
            if out_len == 0 {
                break;
            }
            self.append_output(out, out_len, Some(target_frames));
        }
        Ok(())
    }

    fn process_full_chunk(
        &mut self,
        out: &mut Vec<f32>,
        frame_limit: Option<u64>,
    ) -> AppResult<()> {
        let ch = self.channels;
        let chunk = self.chunk_frames;
        for c in 0..ch {
            self.in_planar[c].clear();
            for f in 0..chunk {
                self.in_planar[c].push(self.pending[f * ch + c]);
            }
        }
        self.pending.drain(..chunk * ch);

        let Some(resampler) = self.inner.as_mut() else {
            return Ok(());
        };
        let (_, out_len) = resampler
            .process_into_buffer(&self.in_planar, &mut self.out_planar, None)
            .map_err(|e| {
                AppError::new(ErrorCode::AudioOutput, format!("resample err: {e}"), true)
            })?;
        self.append_output(out, out_len, frame_limit);
        Ok(())
    }

    fn append_output(&mut self, out: &mut Vec<f32>, out_len: usize, frame_limit: Option<u64>) {
        let ch = self.channels;
        let skip = self.delay_remaining.min(out_len);
        self.delay_remaining -= skip;
        let mut frames = out_len - skip;
        if let Some(limit) = frame_limit {
            let remaining = limit.saturating_sub(self.emitted_frames) as usize;
            frames = frames.min(remaining);
        }
        let planes = &self.out_planar[..ch];
        out.extend((skip..skip + frames).flat_map(|f| planes.iter().map(move |plane| plane[f])));
        self.emitted_frames += frames as u64;
    }

    pub fn reset(&mut self) {
        self.pending.clear();
        self.total_input_frames = 0;
        self.emitted_frames = 0;
        self.flushed = false;
        if let Some(resampler) = self.inner.as_mut() {
            resampler.reset();
            self.delay_remaining = resampler.output_delay();
        }
    }
}
