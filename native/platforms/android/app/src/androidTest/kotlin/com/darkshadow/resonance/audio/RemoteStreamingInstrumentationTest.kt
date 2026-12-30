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
    private data class OriginalCase(
        val albumId: String,
        val trackId: String,
        val albumTitle: String,
        val codec: String,
        val assetName: String,
    )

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
        val meterLongs = LongArray(5)
        val meterFloats = FloatArray(2)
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

            client.commitSeek(2_500L)
            waitUntil("range stream seek jumps playhead", diagnostic = {
                val snap = client.playback.value
                "pos=${meterLongs[1]} phase=${snap?.phase} buffering=${snap?.isBuffering} " +
                    "seek=${snap?.seekKind} err=${snap?.errorMessage}"
            }) {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                val snap = client.playback.value
                meterLongs[1] >= 2_400L && meterLongs[1] < 4_000L &&
                    snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    !snap.isBuffering &&
                    snap.seekKind == SnapshotSeekKind.RANGE_HTTP &&
                    snap.errorMessage == null
            }
            waitUntil("range stream position advances after seek") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 2_700L
            }
            assertEquals("remote streaming must not underrun", 0L, meterLongs[4])
        } finally {
            if (oboeStarted) ResonanceAudioNative.stop()
            runCatching { client.close() }
            fixture.stop()
            root.deleteRecursively()
        }
    }

    @Test
    fun streamsOriginalFlacAacAndMp3ByDefaultThroughCoreAndOboe() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "original-formats-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        val meterLongs = LongArray(5)
        val meterFloats = FloatArray(2)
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
            client.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = client.library.value
                library != null && !library.syncing && library.syncPhase == SnapshotSyncPhase.COMPLETE
            }
            assertTrue(
                "Oboe stream failed to start",
                ResonanceAudioNative.start(client.audioEngineHandlePtr(), 48_000),
            )
            oboeStarted = true

            val cases = listOf(
                OriginalCase("al-01", "tr-01-1", "Album 01", "FLAC", "tone.flac"),
                OriginalCase("al-31", "tr-31-1", "Album 31", "AAC", "tone.m4a"),
                OriginalCase("al-32", "tr-32-1", "Album 32", "MP3", "tone.mp3"),
            )
            val sizes = cases.associate { case ->
                case.trackId to instrumentation.context.assets.open(case.assetName)
                    .use { it.readBytes() }.size
            }
            for (case in cases) {
                val tracks = client.albumTracks(creds.serverId, case.albumId)
                assertEquals(2, tracks.size)
                assertEquals(case.trackId, tracks.first().id)
                assertEquals("Track 1", tracks.first().title)
                assertEquals(case.codec, tracks.first().codec)
            }

            for (case in cases) {
                // Default arguments select StreamQuality.Original.
                client.playTrack(creds.serverId, case.trackId)
                waitUntil("${case.codec} original playing snapshot", diagnostic = {
                    val snap = client.playback.value
                    "track=${snap?.currentTrackId} phase=${snap?.phase} buffering=${snap?.isBuffering} " +
                        "title=${snap?.title} source=${snap?.sourceKind}/${snap?.sourceSummary} " +
                        "seek=${snap?.seekKind} signal=${snap?.signalSummary} dur=${snap?.durationMs} " +
                        "err=${snap?.errorMessage}"
                }) {
                    val snap = client.playback.value
                    snap != null &&
                        snap.currentTrackId == case.trackId &&
                        snap.phase == SnapshotPlaybackPhase.PLAYING &&
                        !snap.isBuffering &&
                        snap.title == "Track 1" &&
                        snap.artist == "Fixture Artist" &&
                        snap.album == case.albumTitle &&
                        snap.sourceKind == SnapshotSourceKind.REMOTE_ORIGINAL &&
                        snap.sourceSummary == "Remote original · ${case.codec}" &&
                        snap.seekKind == SnapshotSeekKind.RANGE_HTTP &&
                        snap.signalSummary?.contains("48.0 kHz") == true &&
                        snap.durationMs >= 4_900UL &&
                        snap.durationMs <= 5_600UL &&
                        snap.errorMessage == null
                }
                waitUntil("${case.codec} Oboe meters advance") {
                    ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                    meterLongs[1] >= 200L && (meterFloats[0] != 0f || meterFloats[1] != 0f)
                }
                assertTrue(
                    "duration should reflect decoded ${case.codec}",
                    meterLongs[3] >= 4_900L,
                )
                assertEquals(
                    "${case.codec} streaming must not underrun",
                    0L,
                    meterLongs[4],
                )
                val bytes = sizes.getValue(case.trackId)
                val expectedGet = "GET /rest/stream id=${case.trackId} format=raw range=bytes=0-${bytes - 1}"
                waitUntil("${case.codec} original raw stream requests") {
                    val requests = fixture.streamRequestLog.toList()
                    requests.any {
                        it == "HEAD /rest/stream id=${case.trackId} format=raw range="
                    } && requests.any { it == expectedGet }
                }
                assertTrue(
                    "original ${case.codec} playback must not transcode: ${fixture.streamRequestLog}",
                    fixture.streamRequestLog.none {
                        it.contains("id=${case.trackId}") && it.contains("format=mp3")
                    },
                )
            }
            assertTrue(
                "default original playback must not request transcode: ${fixture.streamRequestLog}",
                fixture.streamRequestLog.none { it.contains("format=mp3") },
            )
        } finally {
            if (oboeStarted) ResonanceAudioNative.stop()
            runCatching { client.close() }
            fixture.stop()
            root.deleteRecursively()
        }
    }

    @Test
    fun mp3TranscodeSeeksByRestartingAtServerTimeOffset() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "transcode-seek-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        val meterLongs = LongArray(5)
        val meterFloats = FloatArray(2)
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
            client.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = client.library.value
                library != null && !library.syncing && library.syncPhase == SnapshotSyncPhase.COMPLETE
            }
            assertTrue(
                "Oboe stream failed to start",
                ResonanceAudioNative.start(client.audioEngineHandlePtr(), 48_000),
            )
            oboeStarted = true

            client.playTrack(
                creds.serverId,
                "tr-01-1",
                StreamQuality.Mp3Transcode(128u),
                1.0f,
            )
            waitUntil("transcode playing snapshot", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} buffering=${snap?.isBuffering} source=${snap?.sourceKind} " +
                    "seek=${snap?.seekKind} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    !snap.isBuffering &&
                    snap.sourceKind == SnapshotSourceKind.REMOTE_TRANSCODE &&
                    snap.seekKind == SnapshotSeekKind.TRANSCODE_OFFSET &&
                    snap.errorMessage == null
            }
            waitUntil("transcode meters advance") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 150L && (meterFloats[0] != 0f || meterFloats[1] != 0f)
            }
            val beforeSeek = fixture.streamRequestLog.toList()
            assertTrue(
                "expected initial MP3 transcode GET: $beforeSeek",
                beforeSeek.any { it == "GET /rest/stream id=tr-01-1 format=mp3 range=" },
            )
            assertTrue(
                "initial transcode must not use timeOffset: $beforeSeek",
                beforeSeek.none { it.contains("timeOffset=") },
            )

            client.commitSeek(2_000L)
            waitUntil("transcode timeOffset restart request") {
                fixture.streamRequestLog.toList().any {
                    it == "GET /rest/stream id=tr-01-1 format=mp3 range= timeOffset=2"
                }
            }
            waitUntil("transcode restarted at offset", diagnostic = {
                val snap = client.playback.value
                "pos=${meterLongs[1]} phase=${snap?.phase} buffering=${snap?.isBuffering} " +
                    "seek=${snap?.seekKind} err=${snap?.errorMessage}"
            }) {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    !snap.isBuffering &&
                    snap.sourceKind == SnapshotSourceKind.REMOTE_TRANSCODE &&
                    snap.seekKind == SnapshotSeekKind.TRANSCODE_OFFSET &&
                    snap.errorMessage == null &&
                    meterLongs[1] >= 1_900L && meterLongs[1] < 3_500L
            }
            waitUntil("transcode position advances after restart") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 2_200L
            }
            assertEquals(
                SnapshotSeekKind.TRANSCODE_OFFSET,
                client.playback.value?.seekKind,
            )
            assertNull(client.playback.value?.errorMessage)
            assertEquals("transcode playback must not underrun", 0L, meterLongs[4])
        } finally {
            if (oboeStarted) ResonanceAudioNative.stop()
            runCatching { client.close() }
            fixture.stop()
            root.deleteRecursively()
        }
    }

    @Test
    fun transcodeWithoutTimeOffsetClampsSeekToBufferedFrontier() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        fixture.setTranscodeOffsetSupported(false)
        fixture.setStreamChunkDelayMs(200L)
        val root = File(context.cacheDir, "transcode-clamp-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        val meterLongs = LongArray(5)
        val meterFloats = FloatArray(2)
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
            client.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = client.library.value
                library != null && !library.syncing && library.syncPhase == SnapshotSyncPhase.COMPLETE
            }
            assertTrue(
                "Oboe stream failed to start",
                ResonanceAudioNative.start(client.audioEngineHandlePtr(), 48_000),
            )
            oboeStarted = true

            client.playTrack(
                creds.serverId,
                "tr-01-1",
                StreamQuality.Mp3Transcode(128u),
                1.0f,
            )
            waitUntil("buffered-only transcode playing", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} buffering=${snap?.isBuffering} seek=${snap?.seekKind} " +
                    "err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    !snap.isBuffering &&
                    snap.seekKind == SnapshotSeekKind.BUFFERED_ONLY &&
                    snap.errorMessage == null
            }

            client.commitSeek(4_000L)
            waitUntil("buffered-only seek clamps to frontier", diagnostic = {
                val snap = client.playback.value
                "pos=${meterLongs[1]} seek=${snap?.seekKind} max=${snap?.maxSeekableMs} " +
                    "buffering=${snap?.isBuffering} err=${snap?.errorMessage}"
            }) {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                val snap = client.playback.value
                snap != null &&
                    snap.seekKind == SnapshotSeekKind.BUFFERED_ONLY &&
                    snap.maxSeekableMs > 0UL &&
                    snap.maxSeekableMs < 4_000UL &&
                    meterLongs[1] >= 100L
            }
            val snap = requireNotNull(client.playback.value)
            assertEquals(SnapshotSeekKind.BUFFERED_ONLY, snap.seekKind)
            assertNull(snap.errorMessage)
            val limit = snap.maxSeekableMs.toLong()
            assertTrue("expected non-zero buffered frontier: $limit", limit > 0L && limit < 4_000L)
            assertTrue(
                "position ${meterLongs[1]} exceeded buffered frontier $limit",
                meterLongs[1] <= limit + 150L,
            )
            assertTrue(
                "unsupported server must not receive timeOffset: ${fixture.streamRequestLog}",
                fixture.streamRequestLog.none { it.contains("timeOffset=") },
            )
            assertEquals("buffered-only playback must not underrun", 0L, meterLongs[4])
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
