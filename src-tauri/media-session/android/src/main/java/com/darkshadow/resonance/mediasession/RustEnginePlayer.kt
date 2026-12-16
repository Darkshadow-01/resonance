package com.darkshadow.resonance.mediasession

import android.net.Uri
import android.os.Looper
import androidx.media3.common.C
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture

internal data class SessionSnapshotState(
    val status: String = "stopped",
    val trackId: String = "",
    val title: String = "",
    val artist: String = "",
    val album: String = "",
    val coverUri: String? = null,
    val durationMs: Long = 0L,
    val positionMs: Long = 0L,
    val hasNext: Boolean = false,
    val hasPrevious: Boolean = false,
    val shuffle: Boolean = false,
    val repeat: String = "off",
)

/**
 * Shared command bridge owned by the active plugin/service process.
 * Emits typed transport actions back to the Resonance webview via [MediaSessionPlugin].
 */
internal object MediaSessionBridge {
    @Volatile
    var snapshot: SessionSnapshotState = SessionSnapshotState()

    @Volatile
    private var commandEmitter: ((action: String, extras: Map<String, Any?>) -> Unit)? = null

    @Volatile
    private var activePlayer: RustEnginePlayer? = null

    fun attachEmitter(emitter: (action: String, extras: Map<String, Any?>) -> Unit) {
        commandEmitter = emitter
    }

    fun attachPlayer(player: RustEnginePlayer?) {
        activePlayer = player
    }

    fun updateSnapshot(next: SessionSnapshotState) {
        snapshot = next
        activePlayer?.applySnapshot(next)
    }

    fun clearSnapshot() {
        val cleared = SessionSnapshotState()
        snapshot = cleared
        activePlayer?.applySnapshot(cleared)
    }

    fun dispatchCommand(action: String, extras: Map<String, Any?> = emptyMap()) {
        commandEmitter?.invoke(action, extras)
    }
}

/**
 * Media3 [SimpleBasePlayer] adapter backed by the Resonance queue + Rust/Native audio state
 * (ADR-0006). Android lock-screen, quick-settings media tile, Bluetooth AVRCP, and Android Auto
 * controls flow through this adapter into [MediaSessionBridge.dispatchCommand].
 */
@UnstableApi
internal class RustEnginePlayer(looper: Looper) : SimpleBasePlayer(looper) {
    @Volatile
    private var currentSnapshot: SessionSnapshotState = MediaSessionBridge.snapshot

    fun applySnapshot(snapshot: SessionSnapshotState) {
        currentSnapshot = snapshot
        invalidateState()
    }

    override fun getState(): State {
        val s = currentSnapshot
        val hasTrack = s.trackId.isNotEmpty() || s.title.isNotEmpty()
        val playbackState = when {
            !hasTrack || s.status == "stopped" -> Player.STATE_IDLE
            else -> Player.STATE_READY
        }
        val playWhenReady = hasTrack && s.status == "playing"

        val metadataBuilder = MediaMetadata.Builder()
            .setTitle(s.title.ifEmpty { "Resonance" })
            .setArtist(s.artist)
            .setAlbumTitle(s.album)

        val artworkUri = s.coverUri?.takeIf {
            it.startsWith("file://") || it.startsWith("content://") || it.startsWith("https://")
        }
        if (artworkUri != null) {
            metadataBuilder.setArtworkUri(Uri.parse(artworkUri))
        }

        val mediaItem = MediaItemData.Builder(s.trackId.ifEmpty { "idle" })
            .setMediaItem(
                MediaItem.Builder()
                    .setMediaId(s.trackId.ifEmpty { "idle" })
                    .setMediaMetadata(metadataBuilder.build())
                    .build()
            )
            .setDurationUs(if (s.durationMs > 0L) s.durationMs * 1000L else C.TIME_UNSET)
            .build()

        val commandsBuilder = Player.Commands.Builder()
            .addAll(
                Player.COMMAND_PLAY_PAUSE,
                Player.COMMAND_STOP,
                Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
                Player.COMMAND_GET_CURRENT_MEDIA_ITEM,
                Player.COMMAND_GET_METADATA,
                Player.COMMAND_SET_SHUFFLE_MODE,
                Player.COMMAND_SET_REPEAT_MODE,
            )
        if (s.hasNext) {
            commandsBuilder.add(Player.COMMAND_SEEK_TO_NEXT)
            commandsBuilder.add(Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
        }
        if (s.hasPrevious) {
            commandsBuilder.add(Player.COMMAND_SEEK_TO_PREVIOUS)
            commandsBuilder.add(Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
        }

        val repeatMode = when (s.repeat) {
            "one" -> Player.REPEAT_MODE_ONE
            "all" -> Player.REPEAT_MODE_ALL
            else -> Player.REPEAT_MODE_OFF
        }

        return State.Builder()
            .setAvailableCommands(commandsBuilder.build())
            .setPlayWhenReady(playWhenReady, Player.PLAY_WHEN_READY_CHANGE_REASON_USER_REQUEST)
            .setPlaybackState(playbackState)
            .setPlaylist(if (hasTrack) listOf(mediaItem) else emptyList())
            .setCurrentMediaItemIndex(if (hasTrack) 0 else C.INDEX_UNSET)
            .setContentPositionMs(s.positionMs.coerceAtLeast(0L))
            .setShuffleModeEnabled(s.shuffle)
            .setRepeatMode(repeatMode)
            .build()
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> {
        MediaSessionBridge.dispatchCommand(if (playWhenReady) "play" else "pause")
        return Futures.immediateVoidFuture()
    }

    override fun handleStop(): ListenableFuture<*> {
        MediaSessionBridge.dispatchCommand("stop")
        return Futures.immediateVoidFuture()
    }

    override fun handleSeek(
        mediaItemIndex: Int,
        positionMs: Long,
        command: Int,
    ): ListenableFuture<*> {
        when (command) {
            Player.COMMAND_SEEK_TO_NEXT,
            Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> MediaSessionBridge.dispatchCommand("next")
            Player.COMMAND_SEEK_TO_PREVIOUS,
            Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> MediaSessionBridge.dispatchCommand("previous")
            else -> {
                if (positionMs != C.TIME_UNSET) {
                    MediaSessionBridge.dispatchCommand(
                        "setPosition",
                        mapOf("positionMs" to positionMs.coerceAtLeast(0L))
                    )
                }
            }
        }
        return Futures.immediateVoidFuture()
    }

    override fun handleSetShuffleModeEnabled(shuffleModeEnabled: Boolean): ListenableFuture<*> {
        MediaSessionBridge.dispatchCommand("setShuffle", mapOf("shuffle" to shuffleModeEnabled))
        return Futures.immediateVoidFuture()
    }

    override fun handleSetRepeatMode(repeatMode: Int): ListenableFuture<*> {
        val mode = when (repeatMode) {
            Player.REPEAT_MODE_ONE -> "one"
            Player.REPEAT_MODE_ALL -> "all"
            else -> "off"
        }
        MediaSessionBridge.dispatchCommand("setRepeat", mapOf("repeat" to mode))
        return Futures.immediateVoidFuture()
    }
}
