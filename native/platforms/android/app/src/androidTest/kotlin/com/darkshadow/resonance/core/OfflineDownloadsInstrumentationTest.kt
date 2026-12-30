package com.darkshadow.resonance.core

import android.os.ParcelFileDescriptor
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.WorkInfo
import androidx.work.WorkManager
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.audio.ResonanceAudioNative
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import com.darkshadow.resonance.platform.DownloadScheduler
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.DownloadPinKind
import uniffi.resonance.FfiException
import uniffi.resonance.SnapshotDownloadState
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotSeekKind
import uniffi.resonance.SnapshotSourceKind
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
class OfflineDownloadsInstrumentationTest {
    @Test
    fun workManagerDownloadsAlbumThenPlaysOfflineAfterAirplaneModeAndDeletes() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val app = context.applicationContext as ResonanceApplication
        val core = app.coreClient
        val fixture = FixtureSubsonicServer()
        val assetBytes = instrumentation.context.assets.open("tone.flac").use { it.readBytes() }.size
        val meterLongs = LongArray(5)
        val meterFloats = FloatArray(2)
        var workName: String? = null
        var trackWorkName: String? = null
        var airplaneEnabled = false
        var oboeStarted = false
        var creds: uniffi.resonance.ServerCredentials? = null
        try {
            creds = core.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
                allowInsecure = true,
            )
            core.startLibrarySync(creds)

            waitUntil("library sync complete") {
                val library = core.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE
            }

            workName = DownloadScheduler.albumWorkName(creds.serverId, "al-01")
            DownloadScheduler.enqueueAlbum(app, creds.serverId, "al-01")

            waitUntil("WorkManager album download succeeded", timeoutMs = 30_000, diagnostic = {
                val infos = WorkManager.getInstance(app)
                    .getWorkInfosForUniqueWork(workName).get(1, TimeUnit.SECONDS)
                "work=${infos.map { it.state }} snapshots=${core.library.value?.downloads}"
            }) {
                val infos = WorkManager.getInstance(app)
                    .getWorkInfosForUniqueWork(workName).get(1, TimeUnit.SECONDS)
                infos.any { it.state == WorkInfo.State.SUCCEEDED }
            }

            waitUntil("real download progress reaches complete", diagnostic = {
                "downloads=${core.library.value?.downloads}"
            }) {
                val library = core.library.value ?: return@waitUntil false
                library.downloads.size == 2 && library.downloads.all {
                    it.state == SnapshotDownloadState.COMPLETE &&
                        it.downloadedBytes == assetBytes.toULong() &&
                        it.expectedBytes == assetBytes.toULong() &&
                        it.pinned
                }
            }
            assertEquals(2UL, core.library.value?.downloadCount)
            assertTrue(core.downloadStorageUsedBytes() >= (assetBytes * 2).toULong())

            // Individual track downloads are unpinned and deletable directly.
            trackWorkName = DownloadScheduler.trackWorkName(creds.serverId, "tr-02-1")
            DownloadScheduler.enqueueTrack(app, creds.serverId, "tr-02-1")
            waitUntil("WorkManager track download succeeded", timeoutMs = 30_000, diagnostic = {
                val infos = WorkManager.getInstance(app)
                    .getWorkInfosForUniqueWork(trackWorkName).get(1, TimeUnit.SECONDS)
                "work=${infos.map { it.state }} snapshots=${core.library.value?.downloads}"
            }) {
                val infos = WorkManager.getInstance(app)
                    .getWorkInfosForUniqueWork(trackWorkName).get(1, TimeUnit.SECONDS)
                infos.any { it.state == WorkInfo.State.SUCCEEDED }
            }
            waitUntil("single unpinned download complete", diagnostic = {
                "downloads=${core.library.value?.downloads}"
            }) {
                val library = core.library.value ?: return@waitUntil false
                library.downloads.size == 3 &&
                    library.downloads.any {
                        it.trackId == "tr-02-1" &&
                            it.state == SnapshotDownloadState.COMPLETE &&
                            !it.pinned
                    }
            }
            core.deleteDownload(creds.serverId, "tr-02-1")
            waitUntil("single download deleted") {
                val library = core.library.value
                library != null &&
                    library.downloads.size == 2 &&
                    library.downloads.none { it.trackId == "tr-02-1" }
            }

            // Disconnect the emulator network and remove the fixture server, then play offline.
            setAirplaneMode(instrumentation, true)
            airplaneEnabled = true
            fixture.stop()

            oboeStarted = ResonanceAudioNative.start(core.audioEngineHandlePtr(), 48_000)
            assertTrue("Oboe stream failed to start", oboeStarted)
            core.playTrack(creds.serverId, "tr-01-1", StreamQuality.Original, 1.0f)
            waitUntil("offline local download playing", diagnostic = {
                val snap = core.playback.value
                "phase=${snap?.phase} buffering=${snap?.isBuffering} " +
                    "source=${snap?.sourceKind}/${snap?.sourceSummary} seek=${snap?.seekKind} " +
                    "err=${snap?.errorMessage}"
            }) {
                val snap = core.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    !snap.isBuffering &&
                    snap.sourceKind == SnapshotSourceKind.LOCAL_DOWNLOAD &&
                    snap.sourceSummary == "Local download · FLAC" &&
                    snap.seekKind == SnapshotSeekKind.EXACT_LOCAL &&
                    snap.durationMs == 5_000UL
            }
            assertNull(core.playback.value?.errorMessage)
            waitUntil("offline playback meters advance") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 150L && (meterFloats[0] != 0f || meterFloats[1] != 0f)
            }
            ResonanceAudioNative.readMeters(meterLongs, meterFloats)
            assertEquals("offline downloaded playback must not underrun", 0L, meterLongs[4])
            core.pause()

            // Delete album pin group removes both real downloads and exposes empty state.
            val removed = core.deleteDownloadEntity(creds.serverId, DownloadPinKind.ALBUM, "al-01")
            assertEquals(2UL, removed)
            waitUntil("downloads removed from snapshot") {
                val library = core.library.value
                library != null && library.downloads.isEmpty() && library.downloadCount == 0UL
            }
            assertEquals(0UL, core.downloadStorageUsedBytes())

        } finally {
            runCatching { core.pause() }
            if (oboeStarted) {
                runCatching { ResonanceAudioNative.stop() }
            }
            if (airplaneEnabled) {
                runCatching { setAirplaneMode(instrumentation, false) }
            }
            runCatching { fixture.stop() }
            listOfNotNull(workName, trackWorkName).forEach { name ->
                runCatching {
                    WorkManager.getInstance(app).cancelUniqueWork(name)
                }
            }
            creds?.let { active ->
                runCatching {
                    core.deleteDownloadEntity(active.serverId, DownloadPinKind.ALBUM, "al-01")
                }
            }
        }
    }

    @Test
    fun corruptSameLengthDownloadFailsChecksumAndRetryPromotesVerifiedFile() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = java.io.File(context.cacheDir, "download-integrity-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = java.io.File(root, "resonance.sqlite"),
            downloadsDir = java.io.File(root, "downloads"),
            coversDir = java.io.File(root, "covers"),
        )
        val assetBytes = instrumentation.context.assets.open("tone.flac").use { it.readBytes() }.size
        try {
            client.bootstrap()
            val creds = client.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
                allowInsecure = true,
            )
            client.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = client.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE
            }

            fixture.setCorruptStreamOnce(true)
            val failure = try {
                client.downloadTrack(creds.serverId, "tr-01-1")
                null
            } catch (error: FfiException.Failure) {
                error
            }
            assertTrue("corrupted download must fail verification", failure != null)
            assertEquals("Storage", failure!!.code)
            assertTrue(failure.detail.contains("checksum", ignoreCase = true))
            waitUntil("failed download visible and no corrupt file stored", diagnostic = {
                "downloads=${client.library.value?.downloads} used=${client.downloadStorageUsedBytes()}"
            }) {
                val library = client.library.value
                library != null &&
                    library.downloadCount == 0UL &&
                    library.downloads.any {
                        it.trackId == "tr-01-1" && it.state == SnapshotDownloadState.FAILED
                    } &&
                    client.downloadStorageUsedBytes() == 0UL
            }

            client.downloadTrack(creds.serverId, "tr-01-1")
            waitUntil("verified retry completes", diagnostic = {
                "downloads=${client.library.value?.downloads} used=${client.downloadStorageUsedBytes()}"
            }) {
                val library = client.library.value
                library != null && library.downloads.any {
                    it.trackId == "tr-01-1" &&
                        it.state == SnapshotDownloadState.COMPLETE &&
                        it.downloadedBytes == assetBytes.toULong()
                }
            }
            assertEquals(assetBytes.toULong(), client.downloadStorageUsedBytes())
        } finally {
            runCatching { client.close() }
            fixture.stop()
            root.deleteRecursively()
        }
    }

    private fun setAirplaneMode(instrumentation: android.app.Instrumentation, enabled: Boolean) {
        val action = if (enabled) "enable" else "disable"
        val pfd = instrumentation.uiAutomation
            .executeShellCommand("cmd connectivity airplane-mode $action")
        ParcelFileDescriptor.AutoCloseInputStream(pfd).use { it.readBytes() }
        Thread.sleep(750)
    }

    private fun waitUntil(
        tag: String,
        timeoutMs: Long = 10_000,
        diagnostic: () -> String = { "" },
        condition: () -> Boolean,
    ) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag (${diagnostic()})")
            }
            Thread.sleep(25)
        }
    }
}
