package com.darkshadow.resonance.audio

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotSeekKind
import uniffi.resonance.SnapshotSourceKind
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import java.io.File

@RunWith(AndroidJUnit4::class)
class RemoteStreamingInstrumentationTest {
    @Test
    fun streamsOriginalQualityTrackFromFixtureThroughCoreAndOboe() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "remote-stream-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        val meterLongs = LongArray(4)
        val meterFloats = FloatArray(2)
        var oboeStarted = false
        try {
            client.bootstrap()
            val creds = client.connectServer(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
            )
            client.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = client.library.value
                library != null && !library.syncing && library.syncPhase == SnapshotSyncPhase.COMPLETE
            }

            val tracks = client.albumTracks(creds.serverId, "al-01")
            assertEquals(listOf("tr-01-1", "tr-01-2"), tracks.map { it.id })
            assertEquals("FLAC", tracks.first().codec)
            assertEquals("Track 1", tracks.first().title)

            assertTrue(
                "Oboe stream failed to start",
                ResonanceAudioNative.start(client.audioEngineHandlePtr(), 48_000),
            )
            oboeStarted = true

            client.playTrack(creds.serverId, "tr-01-1", StreamQuality.Original, 1.0f)
            waitUntil("remote original playing snapshot", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} buffering=${snap?.isBuffering} title=${snap?.title} " +
                    "source=${snap?.sourceKind}/${snap?.sourceSummary} seek=${snap?.seekKind} " +
                    "signal=${snap?.signalSummary} dur=${snap?.durationMs} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    !snap.isBuffering &&
                    snap.title == "Track 1" &&
                    snap.artist == "Fixture Artist" &&
                    snap.album == "Album 01" &&
                    snap.sourceKind == SnapshotSourceKind.REMOTE_ORIGINAL &&
                    snap.sourceSummary == "Remote original · FLAC" &&
                    snap.seekKind == SnapshotSeekKind.RANGE_HTTP &&
                    snap.signalSummary?.contains("48.0 kHz") == true &&
                    snap.durationMs == 5_000UL
            }

            waitUntil("Oboe meters advance from streamed FLAC") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 200L && (meterFloats[0] != 0f || meterFloats[1] != 0f)
            }
            assertTrue("duration should reflect decoded FLAC", meterLongs[3] >= 4_900L)
            val playing = requireNotNull(client.playback.value)
            assertNull(playing.errorMessage)
            assertTrue(playing.isPlaying)

            val streamRequests = fixture.streamRequestLog.toList()
            assertTrue(
                "expected HEAD metadata request: $streamRequests",
                streamRequests.any { it == "HEAD /rest/stream id=tr-01-1 format=raw range=" },
            )
            assertTrue(
                "expected bounded range GET: $streamRequests",
                streamRequests.any {
                    it == "GET /rest/stream id=tr-01-1 format=raw range=bytes=0-74073"
                },
            )
        } finally {
            if (oboeStarted) ResonanceAudioNative.stop()
            runCatching { client.close() }
            fixture.stop()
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
            Thread.sleep(20)
        }
    }
}
