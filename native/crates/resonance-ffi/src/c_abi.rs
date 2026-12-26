use resonance_audio::SharedRenderState;
use std::slice;
use std::sync::Arc;

/// Opaque C handle holding the real-time consumer view of `SharedRenderState`.
/// Wait-free, lock-free, zero heap allocation inside every exported C function.
pub struct ResonanceAudioHandle {
    render: Arc<SharedRenderState>,
}

impl ResonanceAudioHandle {
    pub fn new(render: Arc<SharedRenderState>) -> Self {
        Self { render }
    }

    pub fn shared(&self) -> Arc<SharedRenderState> {
        Arc::clone(&self.render)
    }
}

#[repr(C)]
pub struct ResonanceMeters {
    pub is_playing: u8,
    pub position_ms: u64,
    pub buffered_ms: u64,
    pub duration_ms: u64,
    pub peak_left: f32,
    pub peak_right: f32,
    pub underrun_count: u32,
}

/// Real-time audio pull callback exposed over raw C ABI.
///
/// # Safety
/// - `handle` must be a valid pointer obtained from `ResonanceCore::audio_engine_handle_ptr()`.
/// - `out_pcm` must point to at least `sample_count` writable `f32` elements.
/// - Must be invoked by a single OS audio thread at a time (SPSC consumer guarantee).
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn resonance_audio_render_f32(
    handle: *mut ResonanceAudioHandle,
    out_pcm: *mut f32,
    sample_count: usize,
) -> usize {
    if handle.is_null() || out_pcm.is_null() || sample_count == 0 {
        return 0;
    }
    let out = slice::from_raw_parts_mut(out_pcm, sample_count);
    // Cast Arc inner pointer for the single OS audio consumer thread.
    // Safety: SPSC contract guarantees only this single thread calls `render_interleaved_f32`.
    let state_ptr = Arc::as_ptr(&(*handle).render) as *mut SharedRenderState;
    (*state_ptr).render_interleaved_f32(out)
}

/// Reads Lane 3 atomic playhead and peak meters with zero locks or allocations.
///
/// # Safety
/// `handle` and `out_meters` must be valid non-null pointers.
#[no_mangle]
#[allow(unsafe_code)]
pub unsafe extern "C" fn resonance_audio_read_meters(
    handle: *const ResonanceAudioHandle,
    out_meters: *mut ResonanceMeters,
) {
    if handle.is_null() || out_meters.is_null() {
        return;
    }
    let handle = &*handle;
    let snap = handle.render.metrics.snapshot();
    *out_meters = ResonanceMeters {
        is_playing: u8::from(snap.is_playing),
        position_ms: snap.position_ms,
        buffered_ms: snap.buffered_ms,
        duration_ms: snap.duration_ms,
        peak_left: snap.peak_left,
        peak_right: snap.peak_right,
        underrun_count: snap.underrun_count,
    };
}
