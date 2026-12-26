package com.darkshadow.resonance.core

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.EqBandSnapshot
import uniffi.resonance.EqFilterKindSnapshot
import uniffi.resonance.EqModeSnapshot
import uniffi.resonance.EqProfileSnapshot
import uniffi.resonance.LocalTrackInput
import uniffi.resonance.OutputRuleSnapshot
import uniffi.resonance.SnapshotPlaybackPhase
import java.io.File

@RunWith(AndroidJUnit4::class)
class EqInstrumentationTest {
    @Test
    fun eqProfilePersistsAcrossRestartAndRouteChangeUpdatesCore() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val root = File(context.cacheDir, "eq-core-${System.nanoTime()}").apply { mkdirs() }
        val db = File(root, "resonance.sqlite")
        val downloads = File(root, "downloads")
        val covers = File(root, "covers")
        var client = CoreClient(db, downloads, covers)
        try {
            client.bootstrap()
            val warm = EqProfileSnapshot(
                id = "warm",
                name = "Warm",
                mode = EqModeSnapshot.SIMPLE,
                enabled = true,
                autoPreamp = true,
                preampDb = 0.0f,
                bands = playlistGains().mapIndexed { index, gain ->
                    EqBandSnapshot(
                        enabled = true,
                        kind = EqFilterKindSnapshot.PEAKING,
                        freqHz = BAND_FREQS[index],
                        gainDb = gain,
                        q = 1.0f,
                    )
                },
                updatedHlc = 100UL,
            )
            client.saveEqProfile(warm)
            client.saveOutputRule(
                OutputRuleSnapshot(
                    id = "transport-bt",
                    transportPattern = "bt",
                    devicePattern = "*",
                    eqProfileId = "warm",
                    replayGainMode = null,
                    updatedHlc = 200UL,
                ),
            )

            val library = requireNotNull(client.library.value)
            assertTrue(library.eqProfiles.any { it.id == "warm" && it.bands.size == 5 })
            assertTrue(library.outputRules.any { it.id == "transport-bt" && it.eqProfileId == "warm" })

            client.updateOutputRoute("speaker", "speaker-default", "Speaker", 48_000)
            waitUntil("speaker resolves flat") {
                client.playback.value?.activeEqProfileId == "flat"
            }
            client.updateOutputRoute("bt", "AA:BB:CC:DD:EE:FF", "AirPods", 48_000)
            waitUntil("bt resolves warm") {
                client.playback.value?.activeEqProfileId == "warm" &&
                    client.playback.value?.activeOutputRoute?.transport == "bt"
            }

            val fixture = File(root, "tone.flac")
            instrumentation.context.assets.open("tone.flac").use { input ->
                fixture.outputStream().use { output -> input.copyTo(output) }
            }
            client.loadLocalQueue(
                listOf(
                    LocalTrackInput(
                        trackId = "eq-fixture",
                        title = "Fixture Tone",
                        artist = "Resonance Test Fixture",
                        album = "EQ Test",
                        coverArtId = null,
                        durationMs = 5_000UL,
                        path = fixture.absolutePath,
                        hintExt = "flac",
                        replayGainLinear = 1.0f,
                    ),
                ),
                0u,
            )
            waitUntil("warm signal summary") {
                val snap = client.playback.value
                snap?.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.signalSummary?.contains("EQ: warm") == true
            }
            client.updateOutputRoute("wired", "wired-headphones", "Wired Headphones", 48_000)
            waitUntil("live route switch updates active profile and signal summary") {
                val snap = client.playback.value
                snap?.activeEqProfileId == "flat" &&
                    snap.signalSummary?.contains("EQ: flat") == true
            }

            client.close()
            client = CoreClient(db, downloads, covers)
            client.bootstrap()
            val reloaded = requireNotNull(client.library.value)
            val warmReloaded = reloaded.eqProfiles.firstOrNull { it.id == "warm" }
                ?: throw AssertionError("warm profile did not survive restart")
            assertEquals(5, warmReloaded.bands.size)
            assertEquals(3.0f, warmReloaded.bands[0].gainDb, 0.001f)
            assertTrue(warmReloaded.enabled)
            assertTrue(reloaded.outputRules.any { it.id == "transport-bt" && it.eqProfileId == "warm" })

            client.updateOutputRoute("bt", "AA:BB:CC:DD:EE:FF", "AirPods", 48_000)
            waitUntil("reopened core applies persisted rule") {
                client.playback.value?.activeEqProfileId == "warm"
            }
        } finally {
            runCatching { client.close() }
            root.deleteRecursively()
        }
    }

    private fun playlistGains(): List<Float> = listOf(3.0f, -1.5f, 2.0f, 0.0f, -2.0f)

    private fun waitUntil(tag: String, timeoutMs: Long = 10_000, condition: () -> Boolean) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag")
            }
            Thread.sleep(20)
        }
    }

    private companion object {
        val BAND_FREQS = listOf(60.0f, 230.0f, 910.0f, 3_600.0f, 14_000.0f)
    }
}
