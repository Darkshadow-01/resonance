package com.darkshadow.resonance.mediasession

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build
import android.os.Looper
import androidx.annotation.OptIn
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService

/**
 * ADR-0006 foreground [MediaSessionService].
 *
 * Hosts a [MediaSession] backed by [RustEnginePlayer], exposes Media3's
 * foreground notification provider on the `resonance_playback` channel, manages
 * Android [AudioFocusRequest] (ducking/pausing on calls & transient losses),
 * and pauses cleanly when audio routes become noisy (unplugged / Bluetooth off).
 */
@OptIn(UnstableApi::class)
class ResonanceMediaSessionService : MediaSessionService() {
    private var mediaSession: MediaSession? = null
    private var enginePlayer: RustEnginePlayer? = null
    private var audioManager: AudioManager? = null
    private var focusRequest: AudioFocusRequest? = null
    private var pausedByTransientFocusLoss = false
    private var noisyReceiverRegistered = false

    private val becomingNoisyReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) {
                MediaSessionBridge.dispatchCommand("pause")
            }
        }
    }

    private val focusChangeListener = AudioManager.OnAudioFocusChangeListener { change ->
        when (change) {
            AudioManager.AUDIOFOCUS_LOSS -> {
                pausedByTransientFocusLoss = false
                MediaSessionBridge.dispatchCommand("pause")
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT,
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                if (MediaSessionBridge.snapshot.status == "playing") {
                    pausedByTransientFocusLoss = true
                    MediaSessionBridge.dispatchCommand("pause")
                }
            }
            AudioManager.AUDIOFOCUS_GAIN -> {
                if (pausedByTransientFocusLoss) {
                    pausedByTransientFocusLoss = false
                    MediaSessionBridge.dispatchCommand("play")
                }
            }
        }
    }

    override fun onCreate() {
        super.onCreate()
        audioManager = getSystemService(Context.AUDIO_SERVICE) as? AudioManager

        val notificationProvider = DefaultMediaNotificationProvider.Builder(this)
            .setChannelId("resonance_playback")
            .setChannelName(R.string.resonance_playback_channel_name)
            .build()
        setMediaNotificationProvider(notificationProvider)

        val player = RustEnginePlayer(Looper.getMainLooper())
        enginePlayer = player
        MediaSessionBridge.attachPlayer(player)

        val launchIntent = packageManager.getLaunchIntentForPackage(packageName)
        val sessionBuilder = MediaSession.Builder(this, player)
        if (launchIntent != null) {
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            sessionBuilder.setSessionActivity(PendingIntent.getActivity(this, 0, launchIntent, flags))
        }
        mediaSession = sessionBuilder.build()

        if (!noisyReceiverRegistered) {
            val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                registerReceiver(becomingNoisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                registerReceiver(becomingNoisyReceiver, filter)
            }
            noisyReceiverRegistered = true
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_REQUEST_FOCUS) {
            requestAudioFocus()
        } else if (intent?.action == ACTION_ABANDON_FOCUS) {
            abandonAudioFocus()
        }
        return super.onStartCommand(intent, flags, startId)
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? {
        return mediaSession
    }

    override fun onDestroy() {
        abandonAudioFocus()
        if (noisyReceiverRegistered) {
            try {
                unregisterReceiver(becomingNoisyReceiver)
            } catch (_: IllegalArgumentException) {
                // Already unregistered.
            }
            noisyReceiverRegistered = false
        }
        MediaSessionBridge.attachPlayer(null)
        mediaSession?.release()
        mediaSession = null
        enginePlayer?.release()
        enginePlayer = null
        super.onDestroy()
    }

    private fun requestAudioFocus() {
        val manager = audioManager ?: return
        val req = focusRequest ?: AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build()
            )
            .setOnAudioFocusChangeListener(focusChangeListener)
            .build()
            .also { focusRequest = it }
        manager.requestAudioFocus(req)
    }

    private fun abandonAudioFocus() {
        val manager = audioManager ?: return
        val req = focusRequest ?: return
        manager.abandonAudioFocusRequest(req)
    }

    companion object {
        internal const val ACTION_REQUEST_FOCUS = "com.darkshadow.resonance.mediasession.REQUEST_FOCUS"
        internal const val ACTION_ABANDON_FOCUS = "com.darkshadow.resonance.mediasession.ABANDON_FOCUS"
    }
}
