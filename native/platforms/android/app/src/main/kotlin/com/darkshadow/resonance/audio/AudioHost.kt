package com.darkshadow.resonance.audio

import android.content.Context
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.os.Handler
import android.os.Looper
import com.darkshadow.resonance.core.CoreClient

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
    private var pendingRouteUpdate: Runnable? = null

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
        audioManager?.registerAudioDeviceCallback(deviceCallback, handler)
        pushCurrentRouteSignature()
        // TODO: Bind Media3 `MediaLibraryService` with custom `Player` forwarding to `core`.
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
            maxRateHz = output?.sampleRates?.maxOrNull() ?: 48_000,
        )
    }
}
