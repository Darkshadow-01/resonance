package com.darkshadow.resonance.core

import android.content.Context
import androidx.compose.runtime.Immutable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import uniffi.resonance.OutputRoute
import uniffi.resonance.ResonanceCore
import uniffi.resonance.SnapshotSeekKind
import uniffi.resonance.StateVersions
import uniffi.resonance.WakeObserver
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
    val seekKind: SnapshotSeekKind = SnapshotSeekKind.EXACT_LOCAL,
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

    private var core: ResonanceCore? = null
    private var lastLibVersion = 0L
    private var lastPlayVersion = 0L

    fun bootstrap() {
        val dbFile = File(context.filesDir, "resonance.sqlite")
        val downloadsDir = File(context.filesDir, "downloads")
        val coversDir = File(context.cacheDir, "covers")
        downloadsDir.mkdirs()
        coversDir.mkdirs()

        val opened = ResonanceCore.open(
            dbFile.absolutePath,
            downloadsDir.absolutePath,
            coversDir.absolutePath,
        )
        core = opened
        opened.setWakeObserver(object : WakeObserver {
            override fun onVersionsChanged(versions: StateVersions) {
                onVersionsChanged(
                    versions.libraryVersion.toLong(),
                    versions.playbackVersion.toLong(),
                )
            }
        })
        refreshLibrary()
        refreshPlayback()
    }

    private fun activeCore(): ResonanceCore =
        checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }

    private fun refreshLibrary() {
        val snap = activeCore().librarySnapshot()
        lastLibVersion = snap.version.toLong()
        _library.value = LibrarySnapshotUi(
            version = snap.version.toLong(),
            albumCount = snap.albumCount.toLong(),
            downloadCount = snap.downloadCount.toLong(),
            syncing = snap.syncing,
        )
    }

    private fun refreshPlayback() {
        val snap = activeCore().playbackSnapshot()
        lastPlayVersion = snap.version.toLong()
        _playback.value = PlaybackSnapshotUi(
            version = snap.version.toLong(),
            isPlaying = snap.isPlaying,
            isBuffering = snap.isBuffering,
            title = snap.title,
            artist = snap.artist,
            durationMs = snap.durationMs.toLong(),
            seekKind = snap.seekKind,
            maxSeekableMs = snap.maxSeekableMs.toLong(),
            activeEqProfileId = snap.activeEqProfileId,
            signalSummary = snap.signalSummary,
        )
    }

    fun onVersionsChanged(libraryVersion: Long, playbackVersion: Long) {
        if (libraryVersion != lastLibVersion) {
            refreshLibrary()
        }
        if (playbackVersion != lastPlayVersion) {
            refreshPlayback()
        }
    }

    fun play() {
        activeCore().play()
        refreshPlayback()
    }

    fun pause() {
        activeCore().pause()
        refreshPlayback()
    }

    fun commitSeek(targetMs: Long) {
        val snap = _playback.value
        val clamped = if (snap.seekKind == SnapshotSeekKind.BUFFERED_ONLY) {
            targetMs.coerceIn(0L, snap.maxSeekableMs)
        } else {
            targetMs.coerceIn(0L, snap.durationMs)
        }
        activeCore().seekMs(clamped.toULong())
        refreshPlayback()
        _meters.update { it.copy(positionMs = clamped) }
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
        activeCore().updateOutputRoute(
            OutputRoute(
                transport = transport,
                deviceKey = deviceKey,
                displayName = displayName,
                maxSampleRateHz = maxRateHz.toUInt(),
            ),
        )
        refreshPlayback()
    }
}
