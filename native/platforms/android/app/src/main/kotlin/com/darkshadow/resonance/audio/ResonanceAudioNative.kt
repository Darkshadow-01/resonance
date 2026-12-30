package com.darkshadow.resonance.audio

/**
 * Thin JNI surface to `oboe_bridge.cpp`.
 * Zero per-call allocations for Lane 3 meter polling via reusable primitive arrays.
 * `outLongs` layout: [isPlaying, positionMs, bufferedMs, durationMs, underrunCount].
 */
object ResonanceAudioNative {
    private var loaded = false

    init {
        runCatching {
            System.loadLibrary("resonance_audio_bridge")
            loaded = true
        }
    }

    fun start(handlePtr: Long, sampleRateHz: Int): Boolean {
        if (!loaded || handlePtr == 0L) return false
        return nativeStart(handlePtr, sampleRateHz)
    }

    fun stop() {
        if (!loaded) return
        nativeStop()
    }

    fun readMeters(outLongs: LongArray, outFloats: FloatArray) {
        if (!loaded) return
        nativeReadMeters(outLongs, outFloats)
    }

    private external fun nativeStart(handlePtr: Long, sampleRateHz: Int): Boolean
    private external fun nativeStop()
    private external fun nativeReadMeters(outLongs: LongArray, outFloats: FloatArray)
}
