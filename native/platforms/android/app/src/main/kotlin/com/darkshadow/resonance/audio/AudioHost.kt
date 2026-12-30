package com.darkshadow.resonance.audio

import android.content.Context
import android.content.Intent
import android.os.Build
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
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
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
    private var scrobbleJob: Job? = null
    private var streamStarted = false
    private var serviceRequested = false
    private var observingRoutes = false
    private var released = false

    private val deviceCallback = object : AudioDeviceCallback() {
        override fun onAudioDevicesAdded(addedDevices: Array<out AudioDeviceInfo>?) {
            scheduleRouteSync()
        }

        override fun onAudioDevicesRemoved(removedDevices: Array<out AudioDeviceInfo>?) {
            scope.launch(Dispatchers.IO) { runCatching { core.pause() } }
            scheduleRouteSync()
        }
    }

    fun startObservingRoutes() {
        if (released || observingRoutes) return
        observingRoutes = true
        audioManager?.registerAudioDeviceCallback(deviceCallback, handler)
        scope.launch(Dispatchers.IO) { pushCurrentRouteSignature() }
        playbackJob = scope.launch(Dispatchers.IO) {
            core.playback.collect { syncPlaybackHost(it) }
        }
    }

    @Synchronized
    private fun syncPlaybackHost(playback: PlaybackSnapshot?) {
        if (released) return
        val hasTrack = playback?.currentTrackId != null
        val shouldReportPosition = hasTrack && playback?.isPlaying == true
        if (shouldReportPosition && scrobbleJob == null) {
            scrobbleJob = scope.launch(Dispatchers.IO) {
                val meterLongs = LongArray(5)
                val meterFloats = FloatArray(2)
                while (isActive) {
                    ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                    runCatching { core.reportPlaybackPosition(meterLongs[1]) }
                    delay(1_000L)
                }
            }
        } else if (!shouldReportPosition) {
            if (scrobbleJob != null) {
                val meterLongs = LongArray(5)
                ResonanceAudioNative.readMeters(meterLongs, FloatArray(2))
                Log.i(TAG, "Playback paused underruns=${meterLongs[4]}")
            }
            scrobbleJob?.cancel()
            scrobbleJob = null
        }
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
            stopMediaService()
        }
    }

    private fun ensureMediaServiceStarted() {
        if (serviceRequested) return
        runCatching {
            val intent = Intent(context, ResonanceMediaService::class.java)
                .setAction(ResonanceMediaService.ACTION_START)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                context.startForegroundService(intent)
            } else {
                context.startService(intent)
            }
            serviceRequested = true
        }.onFailure { error ->
            Log.w(TAG, "Unable to start media playback service", error)
        }
    }

    private fun stopMediaService() {
        if (!serviceRequested) return
        serviceRequested = false
        runCatching {
            context.stopService(Intent(context, ResonanceMediaService::class.java))
        }
    }

    @Synchronized
    fun onMediaServiceDestroyed() {
        serviceRequested = false
    }

    /** Stops Oboe and detaches the core render handle before the core is released. */
    @Synchronized
    fun shutdown() {
        if (released) return
        released = true
        playbackJob?.cancel()
        scrobbleJob?.cancel()
        scrobbleJob = null
        scope.cancel()
        handler.removeCallbacksAndMessages(null)
        audioManager?.unregisterAudioDeviceCallback(deviceCallback)
        ResonanceAudioNative.stop()
        streamStarted = false
        stopMediaService()
    }

    private fun scheduleRouteSync() {
        pendingRouteUpdate?.let { handler.removeCallbacks(it) }
        val task = Runnable { scope.launch(Dispatchers.IO) { pushCurrentRouteSignature() } }
        pendingRouteUpdate = task
        // Debounce rapid Bluetooth/USB route switches by 150 ms.
        handler.postDelayed(task, 150L)
    }

    private fun pushCurrentRouteSignature() {
        val output = audioManager
            ?.getDevices(AudioManager.GET_DEVICES_OUTPUTS)
            ?.filter { it.isSink }
            ?.minByOrNull { outputRoutePriority(it.type) }

        val route = if (output != null) {
            normalizeOutputRoute(
                deviceType = output.type,
                address = output.address,
                productName = output.productName?.toString(),
                sampleRates = output.sampleRates,
            )
        } else {
            normalizeOutputRoute(
                deviceType = AudioDeviceInfo.TYPE_BUILTIN_SPEAKER,
                address = null,
                productName = null,
                sampleRates = null,
            )
        }

        core.updateOutputRoute(
            transport = route.transport,
            deviceKey = route.deviceKey,
            displayName = route.displayName,
            maxRateHz = route.maxSampleRateHz,
        )
    }

    private fun outputRoutePriority(type: Int): Int = when (type) {
        AudioDeviceInfo.TYPE_USB_DEVICE,
        AudioDeviceInfo.TYPE_USB_HEADSET -> 0
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
        AudioDeviceInfo.TYPE_WIRED_HEADSET -> 1
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO,
        AudioDeviceInfo.TYPE_BLE_HEADSET,
        AudioDeviceInfo.TYPE_BLE_SPEAKER -> 2
        AudioDeviceInfo.TYPE_BUILTIN_SPEAKER -> 4
        else -> 3
    }

    private companion object {
        const val TAG = "ResonanceAudioHost"
        const val OUTPUT_SAMPLE_RATE_HZ = 48_000
    }
}

internal data class NormalizedOutputRoute(
    val transport: String,
    val deviceKey: String,
    val displayName: String,
    val maxSampleRateHz: Int,
)

internal fun normalizeOutputRoute(
    deviceType: Int,
    address: String?,
    productName: String?,
    sampleRates: IntArray?,
): NormalizedOutputRoute {
    val transport = when (deviceType) {
        AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
        AudioDeviceInfo.TYPE_BLUETOOTH_SCO,
        AudioDeviceInfo.TYPE_BLE_HEADSET,
        AudioDeviceInfo.TYPE_BLE_SPEAKER -> "bt"
        AudioDeviceInfo.TYPE_USB_DEVICE,
        AudioDeviceInfo.TYPE_USB_HEADSET -> "usb"
        AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
        AudioDeviceInfo.TYPE_WIRED_HEADSET -> "wired"
        else -> "speaker"
    }
    val fallbackName = when (transport) {
        "bt" -> "Bluetooth"
        "usb" -> "USB Audio"
        "wired" -> "Wired Headphones"
        else -> "Speaker"
    }
    val displayName = productName?.trim()?.takeIf { it.isNotEmpty() } ?: fallbackName
    val rawAddress = address?.trim().orEmpty()
    val deviceKey = when {
        rawAddress.isNotEmpty() -> rawAddress.uppercase().replace('-', ':')
        !productName.isNullOrBlank() -> slugifyDeviceName(productName)
        else -> "$transport-default"
    }
    val maxSampleRateHz = sampleRates
        ?.maxOrNull()
        ?.takeIf { it > 0 }
        ?: 48_000
    return NormalizedOutputRoute(
        transport = transport,
        deviceKey = deviceKey,
        displayName = displayName,
        maxSampleRateHz = maxSampleRateHz,
    )
}

private fun slugifyDeviceName(name: String): String {
    val out = StringBuilder()
    for (ch in name.trim().lowercase()) {
        if (ch.isLetterOrDigit()) {
            out.append(ch)
        } else if (out.isNotEmpty() && out.last() != '-') {
            out.append('-')
        }
    }
    while (out.isNotEmpty() && out.last() == '-') {
        out.deleteCharAt(out.length - 1)
    }
    return out.toString().ifEmpty { "device" }
}
