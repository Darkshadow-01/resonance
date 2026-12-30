package com.darkshadow.resonance.audio

import android.view.Choreographer

/**
 * Polls raw C ABI audio meters on Choreographer frames using preallocated primitive arrays.
 * Callers must stop() when the player tab is hidden or the activity leaves STARTED.
 */
class FastMeterPoller(
    private val onMeters: (positionMs: Long, bufferedMs: Long, peakLeft: Float, peakRight: Float) -> Unit,
) {
    private val meterLongs = LongArray(5)
    private val meterFloats = FloatArray(2)
    private val choreographer = Choreographer.getInstance()
    private var running = false

    private val callback = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (!running) return
            ResonanceAudioNative.readMeters(meterLongs, meterFloats)
            onMeters(meterLongs[1], meterLongs[2], meterFloats[0], meterFloats[1])
            choreographer.postFrameCallback(this)
        }
    }

    val isRunning: Boolean
        get() = running

    fun start() {
        if (running) return
        running = true
        choreographer.postFrameCallback(callback)
    }

    fun stop() {
        if (!running) return
        running = false
        choreographer.removeFrameCallback(callback)
    }
}
