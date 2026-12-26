package com.darkshadow.resonance.audio

import android.content.Context
import android.content.Intent
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import android.util.Log
import com.darkshadow.resonance.core.CoreClient
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import uniffi.resonance.PlaybackSnapshot

/**
 * AudioHost: Owns Android AudioManager route detection, Media3 MediaLibraryService/MediaSession
 * adapter (wrapping our Rust engine — NO ExoPlayer decoder stack), and Oboe stream lifecycle.
 */
class AudioHost(
    private val context: Context,
    private val core: CoreClient,
) {
    private val audioManager = context.getSystemService(AudioManager::class.java)
    private val handler = Handler(Looper.getMainLooper())
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private var pendingRouteUpdate: Runnable? = null
    private var playbackJob: Job? = null
    private var streamStarted = false
    private var serviceRequested = false
    private var observingRoutes = false
    private var released = false

    private val deviceCallback = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
            scheduleRouteSync()
        }

        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
            core.pause()
            scheduleRouteSync()
        }
    }

    fun startObservingRoutes() {
        if (released || observingRoutes) return
        observingRoutes = true
        audioManager?.registerAudioDeviceCallback(deviceCallback, handler)
        pushCurrentRouteSignature()
        playbackJob = scope.launch {
            core.playback.collect { syncPlaybackHost(it) }
        }
    }

    private fun syncPlaybackHost(playback: PlaybackSnapshot?) {
        if (released) return
        val hasTrack = playback?.currentTrackId != null
        if (hasTrack) {
            if (!streamStarted) {
                val handlePtr = core.audioEngineHandlePtr()
                streamStarted = ResonanceAudioNative.start(handlePtr, OUTPUT_SAMPLE_RATE_HZ)
                if (!streamStarted) {
                    Log.w(TAG, "Oboe stream failed to start for handle $handlePtr")
                }
            }
            ensureMediaServiceStarted()
        } else if (streamStarted) {
            ResonanceAudioNative.stop()
            streamStarted = false
        }
    }

    private fun ensureMediaServiceStarted() {
        if (serviceRequested) return
        runCatching {
            context.startService(Intent(context, ResonanceMediaService::class.java))
            serviceRequested = true
        }.onFailure { error ->
            Log.w(TAG, "Unable to start media playback service", error)
        }
    }

    /** Stops Oboe and detaches the core render handle before the core is released. */
    fun shutdown() {
        if (released) return
        released = true
        playbackJob?.cancel()
        scope.cancel()
        handler.removeCallbacksAndMessages(null)
        audioManager?.unregisterAudioDeviceCallback(deviceCallback)
        ResonanceAudioNative.stop()
        streamStarted = false
        if (serviceRequested) {
            serviceRequested = false
            runCatching { context.stopService(Intent(context, ResonanceMediaService::class.java)) }
        }
    }

    private fun scheduleRouteSync() {
        pendingRouteUpdate?.let { handler.removeCallbacks(it) }
        val task = Runnable { pushCurrentRouteSignature() }
        pendingRouteUpdate = task
        // Debounce rapid Bluetooth/USB route switches by 150 ms.
        handler.postDelayed(task, 150L)
    }

    private fun pushCurrentRouteSignature() {
        val output = audioManager
            ?.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
            ?.firstOrNull { it.isSink }

        val transport = when (output?.type) {
            AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
            AudioDeviceInfo.TYPE_BLE_HEADSET,
            AudioDeviceInfo.TYPE_BLE_SPEAKER -> "bt"
            AudioDeviceInfo.TYPE_USB_DEVICE,
            AudioDeviceInfo.TYPE_USB_HEADSET -> "usb"
            AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
            AudioDeviceInfo.TYPE_WIRED_HEADSET -> "wired"
            else -> "speaker"
        }

        core.updateOutputRoute(
            transport = transport,
            deviceKey = output?.address?.ifBlank { output.productName?.toString() } ?: "default",
            displayName = output?.productName?.toString() ?: "Speaker",
            maxRateHz = output?.sampleRates?.maxOrNull() ?: OUTPUT_SAMPLE_RATE_HZ,
        )
    }

    private companion object {
        const val TAG = "ResonanceAudioHost"
        const val OUTPUT_SAMPLE_RATE_HZ = 48_000
    }
}
