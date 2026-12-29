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
import uniffi.resonance.LocalTrackInput
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotReplayGainMode
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.PI
import kotlin.math.pow
import kotlin.math.sin

@RunWith(AndroidJUnit4::class)
class FidelityInstrumentationTest {
    @Test
    fun localOpusAndRateMismatchedWavReportAccurateSignalPath() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val root = File(context.cacheDir, "fidelity-local-${System.nanoTime()}").apply { mkdirs() }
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
            assertTrue(
                "Oboe stream failed to start",
                ResonanceAudioNative.start(client.audioEngineHandlePtr(), 48_000),
            )
            oboeStarted = true

            val opus = File(root, "tone.opus")
            instrumentation.context.assets.open("tone.opus").use { input ->
                opus.outputStream().use { output -> input.copyTo(output) }
            }
            val trackGain = 10.0.pow(-3.0 / 20.0).toFloat()
            client.loadLocalQueue(
                listOf(
                    LocalTrackInput(
                        trackId = "fidelity-opus",
                        title = "Fixture Opus",
                        artist = "Resonance Test Fixture",
                        album = "Fidelity",
                        coverArtId = null,
                        durationMs = 5_000UL,
                        path = opus.absolutePath,
                        hintExt = "opus",
                        replayGainLinear = trackGain,
                    ),
                ),
                0u,
            )
            waitUntil("opus bit-direct playback summary", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} signal=${snap?.signalSummary} dur=${snap?.durationMs} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.signalSummary == "48.0 kHz (bit-direct) · EQ: flat · RG -3.0 dB"
            }
            val opusSnap = requireNotNull(client.playback.value)
            assertEquals(5_000UL, opusSnap.durationMs)
            assertNull(opusSnap.errorMessage)
            waitUntil("opus meter position and peak") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 150L && (meterFloats[0] != 0f || meterFloats[1] != 0f)
            }
            assertTrue("opus meter duration ${meterLongs[3]}", meterLongs[3] >= 4_900L)

            val wav = File(root, "tone-44k.wav")
            writePcm16Wav(wav, 44_100, 2, 44_100)
            client.loadLocalQueue(
                listOf(
                    LocalTrackInput(
                        trackId = "fidelity-wav",
                        title = "Fixture 44k WAV",
                        artist = "Resonance Test Fixture",
                        album = "Fidelity",
                        coverArtId = null,
                        durationMs = 1_000UL,
                        path = wav.absolutePath,
                        hintExt = "wav",
                        replayGainLinear = 1.0f,
                    ),
                ),
                0u,
            )
            waitUntil("44.1k resampled playback summary", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} signal=${snap?.signalSummary} dur=${snap?.durationMs} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.signalSummary == "44.1 kHz → 48.0 kHz · EQ: flat"
            }
            val wavSnap = requireNotNull(client.playback.value)
            assertTrue("wav snapshot duration ${wavSnap.durationMs}", kotlin.math.abs(wavSnap.durationMs.toLong() - 1_000L) <= 20L)
            waitUntil("resampled meter position and peak") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 150L && (meterFloats[0] != 0f || meterFloats[1] != 0f)
            }
            assertTrue("wav meter duration ${meterLongs[3]}", kotlin.math.abs(meterLongs[3] - 1_000L) <= 20L)
        } finally {
            if (oboeStarted) ResonanceAudioNative.stop()
            runCatching { client.close() }
            root.deleteRecursively()
        }
    }

    @Test
    fun syncedReplayGainTrackAndAlbumModesReportSignalSummary() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "fidelity-rg-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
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

            client.playTrackWithReplayGain(
                creds.serverId,
                "tr-01-1",
                StreamQuality.Original,
                SnapshotReplayGainMode.TRACK,
            )
            waitUntil("track ReplayGain summary", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} signal=${snap?.signalSummary} dur=${snap?.durationMs} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.signalSummary == "48.0 kHz (bit-direct) · EQ: flat · RG -3.0 dB"
            }

            client.playTrackWithReplayGain(
                creds.serverId,
                "tr-01-1",
                StreamQuality.Original,
                SnapshotReplayGainMode.ALBUM,
            )
            waitUntil("album ReplayGain summary", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} signal=${snap?.signalSummary} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.signalSummary == "48.0 kHz (bit-direct) · EQ: flat · RG -2.5 dB"
            }
        } finally {
            if (oboeStarted) ResonanceAudioNative.stop()
            runCatching { client.close() }
            fixture.stop()
            root.deleteRecursively()
        }
    }

    private fun writePcm16Wav(path: File, sampleRate: Int, channels: Int, frames: Int) {
        val dataSize = frames * channels * 2
        val buffer = ByteBuffer.allocate(44 + dataSize).order(ByteOrder.LITTLE_ENDIAN)
        buffer.put("RIFF".toByteArray(Charsets.US_ASCII))
        buffer.putInt(36 + dataSize)
        buffer.put("WAVE".toByteArray(Charsets.US_ASCII))
        buffer.put("fmt ".toByteArray(Charsets.US_ASCII))
        buffer.putInt(16)
        buffer.putShort(1)
        buffer.putShort(channels.toShort())
        buffer.putInt(sampleRate)
        buffer.putInt(sampleRate * channels * 2)
        buffer.putShort((channels * 2).toShort())
        buffer.putShort(16)
        buffer.put("data".toByteArray(Charsets.US_ASCII))
        buffer.putInt(dataSize)
        for (frame in 0 until frames) {
            val sample = (sin(frame.toDouble() * 440.0 * 2.0 * PI / sampleRate) * 0.45 * 32767.0)
                .toInt()
                .toShort()
            repeat(channels) { buffer.putShort(sample) }
        }
        path.writeBytes(buffer.array())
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
