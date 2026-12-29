package com.darkshadow.resonance.core

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.audio.ResonanceAudioNative
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotReplayGainMode
import uniffi.resonance.SnapshotSeekKind
import uniffi.resonance.SnapshotSourceKind
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import java.io.File

@RunWith(AndroidJUnit4::class)
class PlaybackSettingsInstrumentationTest {
    @Test
    fun playTracksContextTranscodeReplayGainAndSettingsPersistAcrossRestart() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "playback-settings-${System.nanoTime()}").apply { mkdirs() }
        val dbFile = File(root, "resonance.sqlite")
        val downloadsDir = File(root, "downloads")
        val coversDir = File(root, "covers")
        var client = CoreClient(dbFile, downloadsDir, coversDir)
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
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE
            }
            val defaults = requireNotNull(client.library.value)
            assertEquals(StreamQuality.Original, defaults.streamQuality)
            assertEquals(SnapshotReplayGainMode.ALBUM, defaults.replayGainMode)
            assertEquals(10UL * 1024UL * 1024UL * 1024UL, defaults.downloadStorageCapBytes)

            val transcode = StreamQuality.Mp3Transcode(192u)
            client.setStreamQuality(transcode)
            client.setReplayGainMode(SnapshotReplayGainMode.TRACK)
            client.setDownloadStorageCapBytes(1024UL * 1024UL * 1024UL)
            waitUntil("settings reflected in library snapshot") {
                val library = client.library.value
                library != null &&
                    library.streamQuality == transcode &&
                    library.replayGainMode == SnapshotReplayGainMode.TRACK &&
                    library.downloadStorageCapBytes == 1024UL * 1024UL * 1024UL
            }

            oboeStarted = ResonanceAudioNative.start(client.audioEngineHandlePtr(), 48_000)
            assertTrue("Oboe stream failed to start", oboeStarted)
            val tracks = client.albumTracks(creds.serverId, "al-01")
            assertEquals(listOf("tr-01-1", "tr-01-2"), tracks.map { it.id })
            client.playTracks(creds.serverId, tracks.map { it.id }, 0, transcode, SnapshotReplayGainMode.TRACK)
            waitUntil("transcoded album queue playing with track ReplayGain", diagnostic = {
                val snap = client.playback.value
                "phase=${snap?.phase} source=${snap?.sourceKind} seek=${snap?.seekKind} " +
                    "rg=${snap?.replayGainMode} signal=${snap?.signalSummary} queue=${snap?.queue?.size} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.sourceKind == SnapshotSourceKind.REMOTE_TRANSCODE &&
                    snap.seekKind == SnapshotSeekKind.TRANSCODE_OFFSET &&
                    snap.replayGainMode == SnapshotReplayGainMode.TRACK &&
                    snap.queue.size == 2 &&
                    snap.queueIndex == 0u &&
                    snap.signalSummary?.contains("RG ") == true
            }
            assertNull(client.playback.value?.errorMessage)

            client.nextTrack()
            waitUntil("next queue track advances to Track 2", diagnostic = {
                val snap = client.playback.value
                "index=${snap?.queueIndex} title=${snap?.title} err=${snap?.errorMessage}"
            }) {
                val snap = client.playback.value
                snap != null &&
                    snap.queueIndex == 1u &&
                    snap.title == "Track 2"
            }

            // Live mode switch updates the active stream snapshot without reloading.
            client.setReplayGainMode(SnapshotReplayGainMode.OFF)
            waitUntil("live ReplayGain off") {
                client.playback.value?.replayGainMode == SnapshotReplayGainMode.OFF &&
                    client.library.value?.replayGainMode == SnapshotReplayGainMode.OFF
            }

            ResonanceAudioNative.stop()
            oboeStarted = false
            client.close()
            client = CoreClient(dbFile, downloadsDir, coversDir)
            client.bootstrap()
            client.restoreServer(creds)
            val reopened = requireNotNull(client.library.value)
            assertEquals(transcode, reopened.streamQuality)
            assertEquals(SnapshotReplayGainMode.OFF, reopened.replayGainMode)
            assertEquals(1024UL * 1024UL * 1024UL, reopened.downloadStorageCapBytes)
        } finally {
            if (oboeStarted) {
                runCatching { ResonanceAudioNative.stop() }
            }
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
            Thread.sleep(25)
        }
    }
}
