package com.darkshadow.resonance.core

import android.content.Context
import androidx.compose.runtime.Immutable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import java.io.File

@Immutable
data class LibrarySnapshotUi(
    val version: Long = 0L,
    val albumCount: Long = 0L,
    val downloadCount: Long = 0L,
    val syncing: Boolean = false,
)

@Immutable
data class PlaybackSnapshotUi(
    val version: Long = 0L,
    val isPlaying: Boolean = false,
    val isBuffering: Boolean = false,
    val title: String? = null,
    val artist: String? = null,
    val durationMs: Long = 0L,
    val seekKind: String = "ExactLocal",
    val maxSeekableMs: Long = 0L,
    val activeEqProfileId: String = "flat",
    val signalSummary: String? = null,
)

@Immutable
data class FastMetersUi(
    val positionMs: Long = 0L,
    val bufferedMs: Long = 0L,
    val peakLeft: Float = 0f,
    val peakRight: Float = 0f,
)

/**
 * Three strictly isolated state lanes:
 *   1. `library` (0-2 Hz)
 *   2. `playback` (0-10 Hz)
 *   3. `meters` (30-60 Hz polled ONLY while player UI is visible via Choreographer)
 */
class CoreClient(private val context: Context) {
    private val _library = MutableStateFlow(LibrarySnapshotUi())
    val library: StateFlow<LibrarySnapshotUi> = _library.asStateFlow()

    private val _playback = MutableStateFlow(PlaybackSnapshotUi())
    val playback: StateFlow<PlaybackSnapshotUi> = _playback.asStateFlow()

    private val _meters = MutableStateFlow(FastMetersUi())
    val meters: StateFlow<FastMetersUi> = _meters.asStateFlow()

    private var lastLibVersion = 0L
    private var lastPlayVersion = 0L

    fun bootstrap() {
        val dbFile = File(context.filesDir, "resonance.sqlite")
        val downloadsDir = File(context.filesDir, "downloads")
        val coversDir = File(context.cacheDir, "covers")
        downloadsDir.mkdirs()
        coversDir.mkdirs()
        // TODO: Construct UniFFI `ResonanceCore(dbFile.path, downloadsDir.path, coversDir.path)`,
        // attach `WakeListener`, and forward `audioEngineHandlePtr()` to `oboe_bridge.cpp`.
    }

    fun onVersionsChanged(libraryVersion: Long, playbackVersion: Long) {
        if (libraryVersion != lastLibVersion) {
            lastLibVersion = libraryVersion
            // TODO: Pull ONLY `core.librarySnapshot()`.
            _library.update { it.copy(version = libraryVersion) }
        }
        if (playbackVersion != lastPlayVersion) {
            lastPlayVersion = playbackVersion
            // TODO: Pull ONLY `core.playbackSnapshot()`.
            _playback.update { it.copy(version = playbackVersion) }
        }
    }

    fun play() {
        _playback.update { it.copy(isPlaying = true) }
        // TODO: core.play()
    }

    fun pause() {
        _playback.update { it.copy(isPlaying = false) }
        // TODO: core.pause()
    }

    fun commitSeek(targetMs: Long) {
        val snap = _playback.value
        val clamped = if (snap.seekKind == "BufferedOnly") {
            targetMs.coerceIn(0L, snap.maxSeekableMs)
        } else {
            targetMs.coerceIn(0L, snap.durationMs)
        }
        _meters.update { it.copy(positionMs = clamped) }
        // TODO: core.seekMs(clamped)
    }

    fun updateFastMeters(positionMs: Long, bufferedMs: Long, peakLeft: Float, peakRight: Float) {
        _meters.update {
            if (it.positionMs == positionMs && it.bufferedMs == bufferedMs &&
                it.peakLeft == peakLeft && it.peakRight == peakRight
            ) {
                it
            } else {
                FastMetersUi(positionMs, bufferedMs, peakLeft, peakRight)
            }
        }
    }

    fun updateOutputRoute(transport: String, deviceKey: String, displayName: String, maxRateHz: Int) {
        // TODO: core.updateOutputRoute(...)
    }
}
