#include <atomic>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <memory>
#include <mutex>
#include "resonance_audio.h"

#ifdef __ANDROID__
#include <jni.h>
#endif

// Real-time Oboe bridge for Resonance Android.
// Uses PerformanceMode::PowerSaving (large burst buffer) for battery efficiency
// and zero underruns during screen-off playback.

extern "C" {

static std::atomic<ResonanceAudioHandle*> g_audio_handle{nullptr};

void resonance_android_attach_handle(int64_t raw_ptr) {
    g_audio_handle.store(reinterpret_cast<ResonanceAudioHandle*>(raw_ptr), std::memory_order_release);
}

void resonance_android_detach_handle() {
    g_audio_handle.store(nullptr, std::memory_order_release);
}

size_t resonance_android_pull_pcm(float* out_pcm, size_t sample_count) {
    if (out_pcm == nullptr || sample_count == 0) {
        return 0;
    }
    ResonanceAudioHandle* handle = g_audio_handle.load(std::memory_order_acquire);
    if (handle == nullptr) {
        std::memset(out_pcm, 0, sample_count * sizeof(float));
        return sample_count;
    }
    return resonance_audio_render_f32(handle, out_pcm, sample_count);
}

void resonance_android_read_meters(ResonanceMeters* out_meters) {
    if (out_meters == nullptr) {
        return;
    }
    ResonanceAudioHandle* handle = g_audio_handle.load(std::memory_order_acquire);
    if (handle == nullptr) {
        std::memset(out_meters, 0, sizeof(ResonanceMeters));
        return;
    }
    resonance_audio_read_meters(handle, out_meters);
}

} // extern "C"

#ifdef RESONANCE_WITH_OBOE
#include <android/log.h>
#include <oboe/Oboe.h>

#define RESONANCE_AUDIO_LOG(prio, ...) \
    __android_log_print(prio, "ResonanceOboe", __VA_ARGS__)

class ResonanceOboeCallback final : public oboe::AudioStreamDataCallback {
public:
    oboe::DataCallbackResult onAudioReady(
        oboe::AudioStream* /*stream*/,
        void* audioData,
        int32_t numFrames
    ) override {
        auto* out = static_cast<float*>(audioData);
        resonance_android_pull_pcm(out, static_cast<size_t>(numFrames) * 2);
        return oboe::DataCallbackResult::Continue;
    }
};

static std::unique_ptr<ResonanceOboeCallback> g_callback;
static std::shared_ptr<oboe::AudioStream> g_stream;
// Serializes control-plane start/stop only; the RT callback never locks.
static std::mutex g_control_mutex;

static void close_stream_locked() {
    if (g_stream) {
        g_stream->requestStop();
        g_stream->close();
        g_stream.reset();
    }
    g_callback.reset();
}

static bool start_oboe_stream(int32_t sample_rate_hz) {
    std::lock_guard<std::mutex> lock(g_control_mutex);
    close_stream_locked();
    auto callback = std::make_unique<ResonanceOboeCallback>();
    oboe::AudioStreamBuilder builder;
    builder.setDirection(oboe::Direction::Output)
        ->setPerformanceMode(oboe::PerformanceMode::PowerSaving)
        ->setSharingMode(oboe::SharingMode::Shared)
        ->setFormat(oboe::AudioFormat::Float)
        ->setChannelCount(oboe::ChannelCount::Stereo)
        ->setSampleRate(sample_rate_hz > 0 ? sample_rate_hz : 48000)
        ->setUsage(oboe::Usage::Media)
        ->setContentType(oboe::ContentType::Music)
        ->setDataCallback(callback.get());

    std::shared_ptr<oboe::AudioStream> stream;
    oboe::Result result = builder.openStream(stream);
    if (result != oboe::Result::OK || !stream) {
        RESONANCE_AUDIO_LOG(ANDROID_LOG_WARN, "openStream failed: %s",
            oboe::convertToText(result));
        return false;
    }
    g_stream = stream;
    g_callback = std::move(callback);
    result = g_stream->requestStart();
    if (result != oboe::Result::OK) {
        RESONANCE_AUDIO_LOG(ANDROID_LOG_WARN, "requestStart failed: %s (api=%s)",
            oboe::convertToText(result),
            g_stream->getAudioApi() == oboe::AudioApi::AAudio ? "AAudio" : "OpenSLES");
        close_stream_locked();
        return false;
    }
    return true;
}

static void stop_oboe_stream() {
    std::lock_guard<std::mutex> lock(g_control_mutex);
    close_stream_locked();
}
#endif

#ifdef __ANDROID__
extern "C" {

JNIEXPORT jboolean JNICALL
Java_com_darkshadow_resonance_audio_ResonanceAudioNative_nativeStart(
    JNIEnv* /*env*/,
    jobject /*thiz*/,
    jlong handle_ptr,
    jint sample_rate_hz
) {
    resonance_android_attach_handle(static_cast<int64_t>(handle_ptr));
#ifdef RESONANCE_WITH_OBOE
    if (!start_oboe_stream(static_cast<int32_t>(sample_rate_hz))) {
        resonance_android_detach_handle();
        return JNI_FALSE;
    }
    return JNI_TRUE;
#else
    (void)sample_rate_hz;
    return JNI_TRUE;
#endif
}

JNIEXPORT void JNICALL
Java_com_darkshadow_resonance_audio_ResonanceAudioNative_nativeStop(
    JNIEnv* /*env*/,
    jobject /*thiz*/
) {
#ifdef RESONANCE_WITH_OBOE
    stop_oboe_stream();
#endif
    resonance_android_detach_handle();
}

JNIEXPORT void JNICALL
Java_com_darkshadow_resonance_audio_ResonanceAudioNative_nativeReadMeters(
    JNIEnv* env,
    jobject /*thiz*/,
    jlongArray out_longs,
    jfloatArray out_floats
) {
    ResonanceMeters m{};
    resonance_android_read_meters(&m);
    jlong lvals[5] = {
        static_cast<jlong>(m.is_playing),
        static_cast<jlong>(m.position_ms),
        static_cast<jlong>(m.buffered_ms),
        static_cast<jlong>(m.duration_ms),
        static_cast<jlong>(m.underrun_count),
    };
    jfloat fvals[2] = {m.peak_left, m.peak_right};
    if (out_longs != nullptr && env->GetArrayLength(out_longs) >= 5) {
        env->SetLongArrayRegion(out_longs, 0, 5, lvals);
    }
    if (out_floats != nullptr && env->GetArrayLength(out_floats) >= 2) {
        env->SetFloatArrayRegion(out_floats, 0, 2, fvals);
    }
}

} // extern "C"
#endif
