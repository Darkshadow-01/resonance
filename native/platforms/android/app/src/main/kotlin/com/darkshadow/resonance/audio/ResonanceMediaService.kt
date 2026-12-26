package com.darkshadow.resonance.audio

import android.app.PendingIntent
import android.content.Intent
import android.net.Uri
import androidx.annotation.OptIn
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.MediaLibraryService
import androidx.media3.session.MediaSession
import com.darkshadow.resonance.MainActivity
import com.darkshadow.resonance.app.ResonanceApplication
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotRepeatMode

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
        val sessionActivity = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        mediaSession = MediaLibrarySession.Builder(this, player, SessionCallback())
            .setSessionActivity(sessionActivity)
            .build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaLibrarySession? =
        mediaSession

    override fun onDestroy() {
        (application as ResonanceApplication).audioHost.shutdown()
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
        private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        private val meterLongs = LongArray(4)
        private val meterFloats = FloatArray(2)

        init {
            scope.launch {
                app.coreClient.playback.collect { invalidateState() }
            }
        }

        override fun getState(): State {
            val snap = app.coreClient.playback.value
            val hasTrack = snap?.currentTrackId != null && snap.queue.isNotEmpty()
            ResonanceAudioNative.readMeters(meterLongs, meterFloats)
            val positionMs = if (hasTrack) meterLongs[1] else 0L
            val bufferedMs = if (hasTrack) meterLongs[2] else 0L

            val commands = Player.Commands.Builder()
                .addAll(
                    COMMAND_PLAY_PAUSE,
                    COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
                    COMMAND_SEEK_TO_NEXT,
                    COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
                    COMMAND_SEEK_TO_PREVIOUS,
                    COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
                    COMMAND_PREPARE,
                    COMMAND_GET_CURRENT_MEDIA_ITEM,
                    COMMAND_GET_METADATA,
                    COMMAND_GET_TIMELINE,
                )
                .build()

            val playlist = snap?.queue.orEmpty().map { track ->
                val metadata = MediaMetadata.Builder()
                    .setTitle(track.title)
                    .setArtist(track.artist)
                    .setAlbumTitle(track.album)
                    .setDurationMs(track.durationMs.toLong())
                    .apply {
                        track.coverArtId?.let { setArtworkUri(Uri.parse("resonance://cover/$it")) }
                    }
                    .build()
                val mediaItem = MediaItem.Builder()
                    .setMediaId(track.id)
                    .setUri("resonance://track/${track.id}")
                    .setMediaMetadata(metadata)
                    .build()
                MediaItemData.Builder(track.id)
                    .setMediaItem(mediaItem)
                    .setMediaMetadata(metadata)
                    .setDurationUs(track.durationMs.toLong() * 1_000L)
                    .setIsSeekable(true)
                    .build()
            }
            val currentIndex = if (playlist.isEmpty()) {
                0
            } else {
                (snap?.queueIndex?.toInt() ?: 0).coerceIn(0, playlist.lastIndex)
            }
            val playbackState = when {
                snap == null || !hasTrack -> Player.STATE_IDLE
                snap.phase == SnapshotPlaybackPhase.ENDED -> Player.STATE_ENDED
                snap.isBuffering || snap.phase == SnapshotPlaybackPhase.BUFFERING -> Player.STATE_BUFFERING
                else -> Player.STATE_READY
            }

            return State.Builder()
                .setAvailableCommands(commands)
                .setPlayWhenReady(snap?.isPlaying == true, PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
                .setPlaybackState(playbackState)
                .setIsLoading(snap?.isBuffering == true)
                .setPlaylist(playlist)
                .setCurrentMediaItemIndex(currentIndex)
                .setContentPositionMs(positionMs)
                .setContentBufferedPositionMs { bufferedMs }
                .setRepeatMode(
                    when (snap?.repeatMode) {
                        SnapshotRepeatMode.ALL -> Player.REPEAT_MODE_ALL
                        SnapshotRepeatMode.ONE -> Player.REPEAT_MODE_ONE
                        else -> Player.REPEAT_MODE_OFF
                    },
                )
                .setShuffleModeEnabled(snap?.shuffleEnabled == true)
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
            val snap = app.coreClient.playback.value
            if (snap != null && mediaItemIndex != snap.queueIndex.toInt()) {
                runCatching { app.coreClient.playQueueIndex(mediaItemIndex.toUInt()) }
            } else {
                app.coreClient.commitSeek(positionMs)
            }
            invalidateState()
            return Futures.immediateVoidFuture()
        }

        override fun handlePrepare(): ListenableFuture<*> = Futures.immediateVoidFuture()

        override fun handleRelease(): ListenableFuture<*> {
            scope.cancel()
            return Futures.immediateVoidFuture()
        }
    }
}
