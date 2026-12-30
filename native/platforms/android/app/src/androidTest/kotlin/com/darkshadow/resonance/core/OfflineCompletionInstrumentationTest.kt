package com.darkshadow.resonance.core

import android.net.Uri
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.audio.ResonanceAudioNative
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import com.darkshadow.resonance.platform.ServerCredentialStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.FfiException
import uniffi.resonance.ServerCredentials
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotReplayGainMode
import uniffi.resonance.SnapshotSourceKind
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import java.io.File

@RunWith(AndroidJUnit4::class)
class OfflineCompletionInstrumentationTest {
    @Test
    fun offlineSearchCachedCoverDownloadPlaybackAndUnavailableState() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "offline-completion-${System.nanoTime()}").apply { mkdirs() }
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        fun openClient() = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        val client = openClient()
        var offline: CoreClient? = null
        var oboeStarted = false
        try {
            client.bootstrap()
            val creds = client.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
                allowInsecure = true,
            )
            credentialStore.save(creds)
            client.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = client.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE
            }

            val albumSearch = client.searchLocal(creds.serverId, "Album 01", 20)
            assertTrue(albumSearch.albums.any { it.id == "al-01" })
            val trackSearch = client.searchLocal(creds.serverId, "Track 1", 20)
            assertTrue(trackSearch.tracks.any { it.id == "tr-01-1" })

            val coverUrl = client.coverArtUrl("al-01", 256)
            assertNotNull("online cover must be cached", coverUrl)
            val cachedCover = File(Uri.parse(coverUrl!!).path!!)
            assertTrue(cachedCover.exists() && cachedCover.length() > 0L)

            client.downloadTrack(creds.serverId, "tr-01-1")
            waitUntil("offline download complete") {
                client.library.value?.downloads?.any {
                    it.trackId == "tr-01-1" &&
                        it.state == uniffi.resonance.SnapshotDownloadState.COMPLETE
                } == true
            }

            client.close()
            fixture.stop()

            val reopened = openClient().also { offline = it }
            reopened.bootstrap()
            val restored: ServerCredentials = requireNotNull(credentialStore.load())
            reopened.restoreServer(restored)

            assertTrue(
                reopened.searchLocal(creds.serverId, "Album 01", 20)
                    .albums.any { it.id == "al-01" },
            )
            assertTrue(
                reopened.searchLocal(creds.serverId, "Track 1", 20)
                    .tracks.any { it.id == "tr-01-1" },
            )
            assertEquals(coverUrl, reopened.coverArtUrl("al-01", 256))
            assertEquals(coverUrl, reopened.cachedCoverArtUrl("al-01", 256))
            assertNull(reopened.cachedCoverArtUrl("missing-cover", 256))
            assertTrue(cachedCover.exists())

            oboeStarted = ResonanceAudioNative.start(reopened.audioEngineHandlePtr(), 48_000)
            assertTrue("Oboe stream failed to start", oboeStarted)
            reopened.playTracks(
                creds.serverId,
                listOf("tr-01-1"),
                0,
                StreamQuality.Original,
                SnapshotReplayGainMode.ALBUM,
            )
            waitUntil("offline downloaded queue playing", diagnostic = {
                val snap = reopened.playback.value
                "phase=${snap?.phase} source=${snap?.sourceKind}/${snap?.sourceSummary} err=${snap?.errorMessage}"
            }) {
                val snap = reopened.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.sourceKind == SnapshotSourceKind.LOCAL_DOWNLOAD &&
                    snap.sourceSummary == "Local download · FLAC"
            }
            reopened.pause()

            val unavailable = try {
                reopened.playTrack(creds.serverId, "tr-01-2", StreamQuality.Original, 1.0f)
                null
            } catch (error: FfiException.Failure) {
                error
            }
            assertNotNull("non-downloaded track must be unavailable offline", unavailable)
            assertEquals("Network", unavailable!!.code)
            waitUntil("unavailable playback error surfaced") {
                val snap = reopened.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.ENDED &&
                    snap.errorMessage != null
            }
        } finally {
            if (oboeStarted) {
                runCatching { ResonanceAudioNative.stop() }
            }
            runCatching { offline?.pause() }
            runCatching { offline?.close() }
            runCatching { client.close() }
            runCatching { fixture.stop() }
            credentialStore.clear()
            root.deleteRecursively()
        }
    }

    @Test
    fun offlineScrobbleQueuesOnceAtThresholdAndReplaysOnce() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "offline-scrobble-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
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

            client.playTrack(creds.serverId, "tr-01-1", StreamQuality.Original, 1.0f)
            assertFalse(client.reportPlaybackPosition(60_000L))
            client.setScrobbleEnabled(true)
            assertFalse(client.reportPlaybackPosition(59_999L))
            assertEquals(0UL, client.library.value?.outboxPending)

            fixture.setOffline(true)
            assertTrue(client.reportPlaybackPosition(60_000L))
            assertFalse(client.reportPlaybackPosition(90_000L))
            waitUntil("offline scrobble queued once") {
                client.library.value?.outboxPending == 1UL
            }

            val offlineFlush = client.flushOutbox(creds.serverId)
            assertEquals(1UL, offlineFlush.retried)
            assertEquals(1UL, offlineFlush.pending)

            fixture.setOffline(false)
            val recovered = client.flushOutbox(creds.serverId, ignoreBackoff = true)
            assertEquals(1UL, recovered.applied)
            assertEquals(0UL, recovered.pending)
            val noop = client.flushOutbox(creds.serverId, ignoreBackoff = true)
            assertEquals(0UL, noop.applied)
            assertEquals(
                1,
                fixture.appliedMutations.count { it.endpoint == "scrobble" },
            )
        } finally {
            runCatching { client.pause() }
            runCatching { client.close() }
            runCatching { fixture.stop() }
            root.deleteRecursively()
        }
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
