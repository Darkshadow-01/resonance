package com.darkshadow.resonance.mediasession

import android.app.Activity
import android.content.Intent
import android.os.Build
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
internal class MediaSessionSnapshotArgs {
    var status: String = "stopped"
    var trackId: String = ""
    var title: String = ""
    var artist: String = ""
    var album: String = ""
    var coverUri: String? = null
    var durationMs: Long = 0L
    var positionMs: Long = 0L
    var hasNext: Boolean = false
    var hasPrevious: Boolean = false
    var shuffle: Boolean = false
    var repeat: String = "off"
}

/**
 * Tauri mobile plugin binding the Resonance JS PlayerStore to [ResonanceMediaSessionService]
 * and [ResonanceWidgetProvider].
 */
@TauriPlugin
class MediaSessionPlugin(private val activity: Activity) : Plugin(activity) {
    override fun load(webView: android.webkit.WebView) {
        super.load(webView)
        MediaSessionBridge.attachEmitter { action, extras ->
            val payload = JSObject()
            payload.put("action", action)
            for ((k, v) in extras) {
                when (v) {
                    is Boolean -> payload.put(k, v)
                    is Number -> payload.put(k, v)
                    is String -> payload.put(k, v)
                }
            }
            trigger("media-session-command", payload)
        }
    }

    @Command
    fun syncSession(invoke: Invoke) {
        val args = invoke.parseArgs(MediaSessionSnapshotArgs::class.java)
        val snapshot = args.toSnapshot()
        MediaSessionBridge.updateSnapshot(snapshot)

        val ctx = activity.applicationContext
        val serviceIntent = Intent(ctx, ResonanceMediaSessionService::class.java).apply {
            action = if (snapshot.status == "playing") {
                ResonanceMediaSessionService.ACTION_REQUEST_FOCUS
            } else {
                ResonanceMediaSessionService.ACTION_ABANDON_FOCUS
            }
        }
        try {
            if (snapshot.status == "playing" && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ctx.startForegroundService(serviceIntent)
            } else {
                ctx.startService(serviceIntent)
            }
        } catch (_: Exception) {
            // Best-effort if OS background restrictions apply when paused.
        }

        ResonanceWidgetProvider.updateAll(ctx, snapshot)
        invoke.resolve()
    }

    @Command
    fun clearSession(invoke: Invoke) {
        MediaSessionBridge.clearSnapshot()
        val ctx = activity.applicationContext
        try {
            ctx.stopService(Intent(ctx, ResonanceMediaSessionService::class.java))
        } catch (_: Exception) {
            // Service not running.
        }
        ResonanceWidgetProvider.updateAll(ctx, MediaSessionBridge.snapshot)
        invoke.resolve()
    }

    @Command
    fun updateWidget(invoke: Invoke) {
        val args = invoke.parseArgs(MediaSessionSnapshotArgs::class.java)
        val snapshot = args.toSnapshot()
        MediaSessionBridge.updateSnapshot(snapshot)
        ResonanceWidgetProvider.updateAll(activity.applicationContext, snapshot)
        invoke.resolve()
    }

    private fun MediaSessionSnapshotArgs.toSnapshot(): SessionSnapshotState = SessionSnapshotState(
        status = status,
        trackId = trackId,
        title = title,
        artist = artist,
        album = album,
        coverUri = coverUri,
        durationMs = durationMs,
        positionMs = positionMs,
        hasNext = hasNext,
        hasPrevious = hasPrevious,
        shuffle = shuffle,
        repeat = repeat,
    )
}
