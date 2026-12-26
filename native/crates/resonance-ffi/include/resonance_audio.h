#ifndef RESONANCE_AUDIO_H
#define RESONANCE_AUDIO_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Opaque handle to the shared Resonance audio engine.
typedef struct ResonanceAudioHandle ResonanceAudioHandle;

/// Fast Lane 3 snapshot (lock-free atomics, safe to poll at 30-60 Hz while UI visible).
typedef struct {
    uint8_t is_playing;
    uint64_t position_ms;
    uint64_t buffered_ms;
    uint64_t duration_ms;
    float peak_left;
    float peak_right;
    uint32_t underrun_count;
} ResonanceMeters;

/// REAL-TIME AUDIO PULL CALLBACK.
/// Called exclusively from AVAudioSourceNode (Apple) or Oboe onAudioReady (Android).
/// GUARANTEES: zero allocation, zero locks, zero syscalls.
/// Writes `sample_count` interleaved f32 samples into `out_pcm`.
size_t resonance_audio_render_f32(
    ResonanceAudioHandle* handle,
    float* out_pcm,
    size_t sample_count
);

/// Reads Lane 3 atomic playhead and peak meters without touching UniFFI.
void resonance_audio_read_meters(
    const ResonanceAudioHandle* handle,
    ResonanceMeters* out_meters
);

#ifdef __cplusplus
}
#endif

#endif // RESONANCE_AUDIO_H
