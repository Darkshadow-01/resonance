package com.darkshadow.resonance.core

import android.content.Context
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.Immutable
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import uniffi.resonance.AlbumPage
import uniffi.resonance.AlbumPageCursor
import uniffi.resonance.DownloadPinKind
import uniffi.resonance.EqProfileSnapshot
import uniffi.resonance.FfiException
import uniffi.resonance.LibrarySnapshot
import uniffi.resonance.LocalSearchResults
import uniffi.resonance.LocalTrackInput
import uniffi.resonance.OutboxFlushSummary
import uniffi.resonance.OutputRoute
import uniffi.resonance.OutputRuleSnapshot
import uniffi.resonance.PlaybackSnapshot
import uniffi.resonance.ResonanceCore
import uniffi.resonance.ServerCredentials
import uniffi.resonance.SnapshotReplayGainMode
import uniffi.resonance.StateVersions
import uniffi.resonance.StreamQuality
import uniffi.resonance.TrackDto
import uniffi.resonance.WakeObserver
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

@Immutable
data class FastMetersUi(
    val positionMs: Long = 0L,
    val bufferedMs: Long = 0L,
    val peakLeft: Float = 0f,
    val peakRight: Float = 0f,
)

/**
 * Three strictly isolated state lanes:
 *   1. `library` (0-2 Hz, generated LibrarySnapshot)
 *   2. `playback` (0-10 Hz, generated PlaybackSnapshot)
 *   3. `meters` (30-60 Hz polled ONLY while player UI is visible via Choreographer)
 */
class CoreClient(
    private val dbFile: File,
    private val downloadsDir: File,
    private val coversDir: File,
) {
    constructor(context: Context) : this(
        dbFile = File(context.filesDir, "resonance.sqlite"),
        downloadsDir = File(context.filesDir, "downloads"),
        coversDir = File(context.cacheDir, "covers"),
    )

    private val stateLock = Any()
    private val mainHandler = Handler(Looper.getMainLooper())
    private val pendingLibraryVersion = AtomicLong(UNSET_VERSION)
    private val pendingPlaybackVersion = AtomicLong(UNSET_VERSION)
    private val refreshScheduled = AtomicBoolean(false)
    private val drainRunnable = Runnable { drainPendingSnapshots() }

    @Volatile
    private var closed = false

    @Volatile
    private var lastLibraryVersion = UNSET_VERSION

    @Volatile
    private var lastPlaybackVersion = UNSET_VERSION

    private var core: ResonanceCore? = null

    private val _library = MutableStateFlow<LibrarySnapshot?>(null)
    val library: StateFlow<LibrarySnapshot?> = _library.asStateFlow()

    private val _playback = MutableStateFlow<PlaybackSnapshot?>(null)
    val playback: StateFlow<PlaybackSnapshot?> = _playback.asStateFlow()

    private val _meters = MutableStateFlow(FastMetersUi())
    val meters: StateFlow<FastMetersUi> = _meters.asStateFlow()

    private val _credentialError = MutableStateFlow<String?>(null)
    val credentialError: StateFlow<String?> = _credentialError.asStateFlow()

    fun reportCredentialError(message: String?) {
        _credentialError.value = message
    }

    fun bootstrap() {
        synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            if (core != null) return
            downloadsDir.mkdirs()
            coversDir.mkdirs()
            val opened = ResonanceCore.open(
                dbFile.absolutePath,
                downloadsDir.absolutePath,
                coversDir.absolutePath,
            )
            opened.setWakeObserver(object : WakeObserver {
                override fun onVersionsChanged(versions: StateVersions) {
                    onCoreWake(versions)
                }
            })
            core = opened
            val librarySnapshot = opened.librarySnapshot()
            lastLibraryVersion = librarySnapshot.version.toLong()
            _library.value = librarySnapshot
            val playbackSnapshot = opened.playbackSnapshot()
            lastPlaybackVersion = playbackSnapshot.version.toLong()
            _playback.value = playbackSnapshot
        }
    }

    private fun onCoreWake(versions: StateVersions) {
        if (closed) return
        raisePendingVersion(pendingLibraryVersion, versions.libraryVersion.toLong())
        raisePendingVersion(pendingPlaybackVersion, versions.playbackVersion.toLong())
        scheduleRefresh()
    }

    private fun raisePendingVersion(pending: AtomicLong, version: Long) {
        while (true) {
            val current = pending.get()
            if (version <= current || pending.compareAndSet(current, version)) return
        }
    }

    private fun scheduleRefresh() {
        if (closed) return
        if (refreshScheduled.compareAndSet(false, true)) {
            if (!mainHandler.post(drainRunnable)) {
                refreshScheduled.set(false)
            }
        }
    }

    private fun drainPendingSnapshots() {
        try {
            if (closed) return
            while (!closed) {
                val libraryTarget = pendingLibraryVersion.get()
                val playbackTarget = pendingPlaybackVersion.get()
                val pullLibrary = libraryTarget > lastLibraryVersion
                val pullPlayback = playbackTarget > lastPlaybackVersion
                if (!pullLibrary && !pullPlayback) break
                if (pullLibrary) pullLibrarySnapshot(libraryTarget)
                if (pullPlayback) pullPlaybackSnapshot(playbackTarget)
            }
        } finally {
            refreshScheduled.set(false)
            if (!closed && hasPendingSnapshotChanges()) {
                scheduleRefresh()
            }
        }
    }

    private fun hasPendingSnapshotChanges(): Boolean =
        pendingLibraryVersion.get() > lastLibraryVersion ||
            pendingPlaybackVersion.get() > lastPlaybackVersion

    private fun pullLibrarySnapshot(targetVersion: Long) {
        synchronized(stateLock) {
            if (closed || targetVersion <= lastLibraryVersion) return
            val opened = core ?: return
            val snapshot = opened.librarySnapshot()
            lastLibraryVersion = maxOf(targetVersion, snapshot.version.toLong())
            _library.value = snapshot
        }
    }

    private fun pullPlaybackSnapshot(targetVersion: Long) {
        synchronized(stateLock) {
            if (closed || targetVersion <= lastPlaybackVersion) return
            val opened = core ?: return
            val snapshot = opened.playbackSnapshot()
            lastPlaybackVersion = maxOf(targetVersion, snapshot.version.toLong())
            _playback.value = snapshot
        }
    }

    private inline fun <T> withCore(block: (ResonanceCore) -> T): T = synchronized(stateLock) {
        check(!closed) { "CoreClient is closed" }
        val opened = checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        block(opened)
    }

    fun albumTracks(serverId: String, albumId: String): List<TrackDto> =
        withCore { it.albumTracks(serverId, albumId) }

    fun playTrack(
        serverId: String,
        trackId: String,
        quality: StreamQuality = StreamQuality.Original,
        replayGainLinear: Float = 1.0f,
    ) {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        opened.playTrack(serverId, trackId, quality, replayGainLinear)
    }

    fun playTrackWithReplayGain(
        serverId: String,
        trackId: String,
        quality: StreamQuality = StreamQuality.Original,
        replayGainMode: SnapshotReplayGainMode,
    ) {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        opened.playTrackWithReplayGain(serverId, trackId, quality, replayGainMode)
    }

    fun playTracks(
        serverId: String,
        trackIds: List<String>,
        startIndex: Int = 0,
        quality: StreamQuality = StreamQuality.Original,
        replayGainMode: SnapshotReplayGainMode,
    ) {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        opened.playTracks(serverId, trackIds, startIndex.coerceAtLeast(0).toUInt(), quality, replayGainMode)
    }

    fun setStreamQuality(quality: StreamQuality) {
        withCore { opened ->
            opened.setStreamQuality(quality)
            publishLibrarySnapshot(opened)
        }
    }

    fun setReplayGainMode(mode: SnapshotReplayGainMode) {
        withCore { opened ->
            opened.setReplayGainMode(mode)
            publishLibrarySnapshot(opened)
        }
    }

    fun retryPlayback() {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        opened.retryPlayback()
    }

    fun loadLocalQueue(tracks: List<LocalTrackInput>, startIndex: UInt = 0u) {
        withCore { it.loadLocalQueue(tracks, startIndex) }
    }

    fun playQueueIndex(index: UInt) {
        withCore { it.playQueueIndex(index) }
    }

    fun play() {
        withCore { it.play() }
    }

    fun pause() {
        withCore { it.pause() }
    }

    fun nextTrack() {
        withCore { it.nextTrack() }
    }

    fun previousTrack() {
        withCore { it.previousTrack() }
    }

    fun toggleShuffle(seed: ULong) {
        withCore { it.toggleShuffle(seed) }
    }

    fun cycleRepeat() {
        withCore { it.cycleRepeat() }
    }

    fun removeQueueIndex(index: UInt) {
        withCore { it.removeQueueIndex(index) }
    }

    fun moveQueueItem(fromIndex: UInt, toIndex: UInt) {
        withCore { it.moveQueueItem(fromIndex, toIndex) }
    }

    fun audioEngineHandlePtr(): Long = withCore { it.audioEngineHandlePtr().toLong() }

    fun connectServer(serverUrl: String, username: String, password: String, salt: String): ServerCredentials =
        connectServerWithInsecure(serverUrl, username, password, salt, allowInsecure = false)

    fun connectServerWithInsecure(
        serverUrl: String,
        username: String,
        password: String,
        salt: String,
        allowInsecure: Boolean,
    ): ServerCredentials {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        val credentials = opened.connectServerWithInsecure(
            serverUrl,
            username,
            password,
            salt,
            allowInsecure,
        )
        publishLibrarySnapshot(opened)
        return credentials
    }

    fun connectSavedServer(
        credentials: ServerCredentials,
        allowInsecure: Boolean,
    ): ServerCredentials {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        val result = opened.connectSavedServer(credentials, allowInsecure)
        publishLibrarySnapshot(opened)
        return result
    }

    fun restoreServer(credentials: ServerCredentials) {
        val snapshot = withCore {
            it.restoreServer(credentials)
            it.librarySnapshot()
        }
        synchronized(stateLock) {
            if (!closed) {
                lastLibraryVersion = maxOf(lastLibraryVersion, snapshot.version.toLong())
                _library.value = snapshot
            }
        }
    }

    fun serverAllowInsecure(serverId: String): Boolean =
        withCore { it.serverAllowInsecure(serverId) }

    fun startLibrarySync(credentials: ServerCredentials) {
        val snapshot = withCore {
            it.startLibrarySync(credentials)
            it.librarySnapshot()
        }
        synchronized(stateLock) {
            if (!closed) {
                lastLibraryVersion = maxOf(lastLibraryVersion, snapshot.version.toLong())
                _library.value = snapshot
            }
        }
    }

    fun searchLocal(serverId: String, query: String, limit: Int = 50): LocalSearchResults =
        withCore {
            it.searchLocal(serverId, query, limit.coerceIn(1, 100).toUInt())
        }

    fun albumsPage(serverId: String, limit: Int, cursor: AlbumPageCursor?): AlbumPage =
        withCore {
            it.albumsPage(
                serverId,
                limit.coerceIn(1, 200).toUInt(),
                cursor?.sortValue,
                cursor?.tieBreakerId,
            )
        }

    fun coverArtUrl(coverArtId: String, sizePx: Int): String? = withCore {
        it.coverArtUrl(coverArtId, sizePx.coerceIn(16, 2048).toUInt())
    }

    fun cachedCoverArtUrl(coverArtId: String, sizePx: Int): String? = withCore {
        it.cachedCoverArtUrl(coverArtId, sizePx.coerceIn(16, 2048).toUInt())
    }

    fun reportPlaybackPosition(positionMs: Long): Boolean =
        withCore { it.reportPlaybackPosition(positionMs.coerceAtLeast(0L).toULong()) }

    fun downloadTrack(
        serverId: String,
        trackId: String,
        pinKind: DownloadPinKind? = null,
        pinEntityId: String? = null,
    ) {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        opened.downloadTrack(serverId, trackId, pinKind, pinEntityId)
    }

    fun deleteDownload(serverId: String, trackId: String) {
        withCore { it.deleteDownload(serverId, trackId) }
    }

    fun deleteDownloadEntity(serverId: String, pinKind: DownloadPinKind, pinEntityId: String): ULong =
        withCore { it.deleteDownloadEntity(serverId, pinKind, pinEntityId) }

    fun setDownloadStorageCapBytes(capBytes: ULong) {
        withCore { opened ->
            opened.setDownloadStorageCapBytes(capBytes)
            publishLibrarySnapshot(opened)
        }
    }

    fun setWifiOnlyDownloads(enabled: Boolean) {
        withCore { opened ->
            opened.setWifiOnlyDownloads(enabled)
            publishLibrarySnapshot(opened)
        }
    }

    fun setRequireHttps(required: Boolean) {
        withCore { opened ->
            opened.setRequireHttps(required)
            publishLibrarySnapshot(opened)
        }
    }

    fun setScrobbleEnabled(enabled: Boolean) {
        withCore { opened ->
            opened.setScrobbleEnabled(enabled)
            publishLibrarySnapshot(opened)
        }
    }

    fun downloadStorageUsedBytes(): ULong = withCore { it.downloadStorageUsedBytes() }

    fun setTrackStarred(serverId: String, trackId: String, starred: Boolean) {
        withCore { opened ->
            opened.setTrackStarred(serverId, trackId, starred)
            publishLibrarySnapshot(opened)
        }
    }

    fun setTrackRating(serverId: String, trackId: String, rating: Int) {
        withCore { opened ->
            opened.setTrackRating(serverId, trackId, rating.coerceIn(0, 5).toUByte())
            publishLibrarySnapshot(opened)
        }
    }

    fun scrobbleTrack(serverId: String, trackId: String, playedAtMs: Long) {
        withCore { opened ->
            opened.scrobbleTrack(serverId, trackId, playedAtMs)
            publishLibrarySnapshot(opened)
        }
    }

    fun createPlaylist(serverId: String, name: String, trackIds: List<String>): String =
        withCore { opened ->
            opened.createPlaylist(serverId, name, trackIds).also {
                publishLibrarySnapshot(opened)
            }
        }

    fun addPlaylistTrack(serverId: String, playlistId: String, trackId: String) {
        withCore { opened ->
            opened.addPlaylistTrack(serverId, playlistId, trackId)
            publishLibrarySnapshot(opened)
        }
    }

    fun removePlaylistTrack(serverId: String, playlistId: String, index: Int) {
        withCore { opened ->
            opened.removePlaylistTrack(serverId, playlistId, index.coerceAtLeast(0).toUInt())
            publishLibrarySnapshot(opened)
        }
    }

    fun retryFailedMutations(serverId: String): ULong =
        withCore { opened ->
            opened.retryFailedMutations(serverId).also { publishLibrarySnapshot(opened) }
        }

    fun flushOutbox(serverId: String, ignoreBackoff: Boolean = false): OutboxFlushSummary {
        val opened = synchronized(stateLock) {
            check(!closed) { "CoreClient is closed" }
            checkNotNull(core) { "CoreClient.bootstrap() must run before core commands" }
        }
        return opened.flushOutbox(serverId, ignoreBackoff).also {
            publishLibrarySnapshot(opened)
        }
    }

    private fun publishLibrarySnapshot(opened: ResonanceCore) {
        val snapshot = opened.librarySnapshot()
        synchronized(stateLock) {
            if (!closed) {
                lastLibraryVersion = maxOf(lastLibraryVersion, snapshot.version.toLong())
                _library.value = snapshot
            }
        }
    }

    fun commitSeek(targetMs: Long) {
        withCore { it.seekMs(targetMs.coerceAtLeast(0L).toULong()) }
    }

    fun updateFastMeters(positionMs: Long, bufferedMs: Long, peakLeft: Float, peakRight: Float) {
        val current = _meters.value
        if (current.positionMs == positionMs && current.bufferedMs == bufferedMs &&
            current.peakLeft == peakLeft && current.peakRight == peakRight
        ) {
            return
        }
        _meters.value = FastMetersUi(positionMs, bufferedMs, peakLeft, peakRight)
    }

    fun updateOutputRoute(transport: String, deviceKey: String, displayName: String, maxRateHz: Int) {
        withCore {
            it.updateOutputRoute(
                OutputRoute(
                    transport = transport,
                    deviceKey = deviceKey,
                    displayName = displayName,
                    maxSampleRateHz = maxRateHz.toUInt(),
                ),
            )
        }
    }

    fun saveEqProfile(profile: EqProfileSnapshot) {
        withCore { opened ->
            opened.saveEqProfile(profile)
            publishLibrarySnapshot(opened)
        }
    }

    fun saveOutputRule(rule: OutputRuleSnapshot) {
        withCore { opened ->
            opened.saveOutputRule(rule)
            publishLibrarySnapshot(opened)
        }
    }

    fun close() {
        synchronized(stateLock) {
            if (closed) return
            closed = true
            mainHandler.removeCallbacks(drainRunnable)
            refreshScheduled.set(false)
            val opened = core
            core = null
            if (opened != null) {
                runCatching { opened.clearWakeObserver() }
                opened.close()
            }
        }
    }

    private companion object {
        const val UNSET_VERSION = -1L
    }
}

internal fun safeCoreErrorMessage(error: Throwable, fallback: String): String =
    sanitizeErrorMessage(error, fallback)
