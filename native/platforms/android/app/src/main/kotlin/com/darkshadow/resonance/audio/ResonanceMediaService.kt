package com.darkshadow.resonance.audio

import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import com.darkshadow.resonance.app.ResonanceApplication
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

/**
 * Media3 foreground service wrapping the shared Rust engine via `SimpleBasePlayer`.
 * Deliberately contains NO ExoPlayer decoder stack so DSP, ReplayGain, EQ, and
 * gapless decoding stay 100% deterministic in Rust.
 */
@OptIn(UnstableApi::class)
class ResonanceMediaService : MediaLibraryService() {
    private var mediaSession: MediaLibrarySession? = null

    override fun onCreate() {
        super.onCreate()
        val app = application as ResonanceApplication
        val player = RustEngineMedia3Player(app)
        mediaSession = MediaLibrarySession.Builder(this, player, SessionCallback()).build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? =
        mediaSession

    override fun onDestroy() {
        mediaSession?.run {
            player.release()
            release()
            mediaSession = null
        }
        super.onDestroy()
    }

    private class SessionCallback : MediaLibrarySession.Callback

    private class RustEngineMedia3Player(
        private val app: ResonanceApplication,
    ) : SimpleBasePlayer(app.mainLooper) {

        override fun getState(): State {
            val snap = app.coreClient.playback.value
            val meters = app.coreClient.meters.value
            val commands = Player.Commands.Builder()
                .addAll(
                    COMMAND_PLAY_PAUSE,
                    COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
                    COMMAND_PREPARE,
                    COMMAND_GET_CURRENT_MEDIA_ITEM,
                )
                .build()

            val playlist = if (snap?.title != null) {
                listOf(
                    MediaItemData.Builder("current")
                        .setMediaItem(MediaItem.fromUri("resonance://current"))
                        .setDurationUs(snap.durationMs.toLong() * 1_000L)
                        .build()
                )
            } else {
                emptyList()
            }

            return State.Builder()
                .setAvailableCommands(commands)
                .setPlayWhenReady(snap?.isPlaying == true, PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                .setPlaybackState(if (snap?.isBuffering == true) STATE_BUFFERING else STATE_READY)
                .setPlaylist(playlist)
                .setContentPositionMs { meters.positionMs }
                .build()
        }

        override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
            if (playWhenReady) app.coreClient.play() else app.coreClient.pause()
            invalidateState()
            return Futures.immediateVoidFuture()
        }

        override fun handleSeek(
            mediaItemIndex: Int,
            positionMs: Long,
            seekCommand: Int,
        ): ListenableFuture<*> {
            app.coreClient.commitSeek(positionMs)
            invalidateState()
            return Futures.immediateVoidFuture()
        }
    }
}
