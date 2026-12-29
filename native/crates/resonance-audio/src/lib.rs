//! Pure audio decoding, DSP, gapless dual-slot staging, and lock-free render pipeline.
//!
//! Hard rules:
//! - No OS audio output drivers (`cpal` lives only in an optional desktop shell).
//! - No SQLite, no HTTP client, no async runtime inside this crate.
//! - `AudioEngine::render_interleaved_f32` does ZERO heap allocation, ZERO locks, ZERO syscalls.

pub mod decode;
pub mod dsp;
pub mod engine;
pub mod metrics;
pub mod opus;
pub mod resample;
pub mod ring_buffer;
pub mod source;
pub mod worker;

pub use decode::{DecodedStreamInfo, TrackDecoder};
pub use dsp::{BiquadFilter, DspChain, SignalPathReport, LIMITER_CEILING};
pub use engine::{AudioCommand, AudioConfig, AudioEngine, PlaybackPhase};
pub use metrics::{AudioMetersSnapshot, AtomicAudioMetrics};
pub use resample::OptionalResampler;
pub use ring_buffer::SpscPcmRing;
pub use source::{ByteSource, LocalFileSource, SourceDescriptor};
pub use worker::{AudioEvent, AudioWorker, SharedRenderState};
