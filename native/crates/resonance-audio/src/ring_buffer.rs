use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Single-producer (decode thread), single-consumer (OS audio callback) PCM ring buffer.
///
/// Capacity is rounded up to a power of two so wrap-around is a bitmask.
/// - Zero allocations after construction.
/// - Zero mutexes.
/// - Zero syscalls.
pub struct SpscPcmRing {
    buffer: Box<[UnsafeCell<f32>]>,
    mask: usize,
    read_idx: AtomicUsize,
    write_idx: AtomicUsize,
}

// Safety: SPSC contract enforced by caller — exactly one producer calls `push_slice`,
// exactly one consumer calls `pop_slice`, synchronized via Acquire/Release indices.
#[allow(unsafe_code)]
unsafe impl Send for SpscPcmRing {}
#[allow(unsafe_code)]
unsafe impl Sync for SpscPcmRing {}

impl SpscPcmRing {
    /// Allocates a ring holding at least `min_samples` interleaved `f32` samples.
    pub fn with_capacity(min_samples: usize) -> Self {
        let cap = min_samples.max(256).next_power_of_two();
        let mut vec = Vec::with_capacity(cap);
        for _ in 0..cap {
            vec.push(UnsafeCell::new(0.0));
        }
        Self {
            buffer: vec.into_boxed_slice(),
            mask: cap - 1,
            read_idx: AtomicUsize::new(0),
            write_idx: AtomicUsize::new(0),
        }
    }

    #[inline]
    pub fn capacity(&self) -> usize {
        self.buffer.len()
    }

    #[inline]
    pub fn available_read(&self) -> usize {
        let w = self.write_idx.load(Ordering::Acquire);
        let r = self.read_idx.load(Ordering::Relaxed);
        w.wrapping_sub(r)
    }

    #[inline]
    pub fn available_write(&self) -> usize {
        let r = self.read_idx.load(Ordering::Acquire);
        let w = self.write_idx.load(Ordering::Relaxed);
        self.capacity().saturating_sub(w.wrapping_sub(r))
    }

    /// Producer only. Returns number of samples written.
    #[inline]
    #[allow(unsafe_code)]
    pub fn push_slice(&self, src: &[f32]) -> usize {
        let r = self.read_idx.load(Ordering::Acquire);
        let w = self.write_idx.load(Ordering::Relaxed);
        let free = self.capacity().saturating_sub(w.wrapping_sub(r));
        let count = src.len().min(free);
        if count == 0 {
            return 0;
        }
        for (i, &sample) in src.iter().take(count).enumerate() {
            let slot = (w.wrapping_add(i)) & self.mask;
            // Safety: `slot` is exclusively owned by the producer until `write_idx` advances.
            unsafe {
                *self.buffer[slot].get() = sample;
            }
        }
        self.write_idx
            .store(w.wrapping_add(count), Ordering::Release);
        count
    }

    /// Consumer only (real-time audio thread). Returns number of samples copied.
    #[inline]
    #[allow(unsafe_code)]
    pub fn pop_slice(&self, dst: &mut [f32]) -> usize {
        let w = self.write_idx.load(Ordering::Acquire);
        let r = self.read_idx.load(Ordering::Relaxed);
        let avail = w.wrapping_sub(r);
        let count = dst.len().min(avail);
        if count == 0 {
            return 0;
        }
        for (i, out) in dst.iter_mut().take(count).enumerate() {
            let slot = (r.wrapping_add(i)) & self.mask;
            // Safety: `slot` is published by producer's Release store and read before `read_idx` advances.
            *out = unsafe { *self.buffer[slot].get() };
        }
        self.read_idx
            .store(r.wrapping_add(count), Ordering::Release);
        count
    }

    /// Producer only when consumer is paused/flushed (e.g., hard seek).
    #[inline]
    pub fn reset(&self) {
        let w = self.write_idx.load(Ordering::Relaxed);
        self.read_idx.store(w, Ordering::Release);
    }
}
