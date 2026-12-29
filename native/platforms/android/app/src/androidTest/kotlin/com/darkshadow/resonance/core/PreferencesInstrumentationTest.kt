package com.darkshadow.resonance.core

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.work.NetworkType
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import com.darkshadow.resonance.platform.DownloadScheduler
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.FfiException
import uniffi.resonance.StreamQuality
import java.io.File

private val GIB_BYTES = 1024UL * 1024UL * 1024UL

@RunWith(AndroidJUnit4::class)
class PreferencesInstrumentationTest {
    @Test
    fun freshCoreDefaultsMatchSpecThenPersistAcrossRestart() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "preferences-${System.nanoTime()}").apply { mkdirs() }
        val dbFile = File(root, "resonance.sqlite")
        val downloadsDir = File(root, "downloads")
        val coversDir = File(root, "covers")
        var client = CoreClient(dbFile, downloadsDir, coversDir)
        try {
            client.bootstrap()
            val defaults = requireNotNull(client.library.value)
            assertEquals(StreamQuality.Original, defaults.streamQuality)
            assertTrue(defaults.wifiOnlyDownloads)
            assertTrue(defaults.requireHttps)
            assertFalse(defaults.scrobbleEnabled)
            assertEquals(10UL * GIB_BYTES, defaults.downloadStorageCapBytes)

            val creds = client.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
                allowInsecure = true,
            )
            assertEquals(fixture.baseUrl, creds.serverUrl)

            val transcode = StreamQuality.Mp3Transcode(192u)
            client.setStreamQuality(transcode)
            client.setWifiOnlyDownloads(false)
            client.setRequireHttps(false)
            client.setScrobbleEnabled(true)
            client.setDownloadStorageCapBytes(12UL * GIB_BYTES)
            waitUntil("preferences reflected in snapshot") {
                val library = client.library.value
                library != null &&
                    library.streamQuality == transcode &&
                    !library.wifiOnlyDownloads &&
                    !library.requireHttps &&
                    library.scrobbleEnabled &&
                    library.downloadStorageCapBytes == 12UL * GIB_BYTES
            }

            val invalid = runCatching { client.setDownloadStorageCapBytes(0UL) }.exceptionOrNull()
            assertTrue("zero cap must fail validation", invalid is FfiException.Failure)
            assertEquals("InvalidState", (invalid as FfiException.Failure).code)
            assertEquals(12UL * GIB_BYTES, client.library.value?.downloadStorageCapBytes)

            client.close()
            client = CoreClient(dbFile, downloadsDir, coversDir)
            client.bootstrap()
            val restored = requireNotNull(client.library.value)
            assertEquals(transcode, restored.streamQuality)
            assertFalse(restored.wifiOnlyDownloads)
            assertFalse(restored.requireHttps)
            assertTrue(restored.scrobbleEnabled)
            assertEquals(12UL * GIB_BYTES, restored.downloadStorageCapBytes)
        } finally {
            runCatching { client.close() }
            fixture.stop()
            root.deleteRecursively()
        }
    }

    @Test
    fun wifiOnlyPreferenceSelectsUnmeteredOrMeteredDownloadConstraint() {
        assertEquals(NetworkType.UNMETERED, DownloadScheduler.requiredNetworkType(wifiOnly = true))
        assertEquals(NetworkType.CONNECTED, DownloadScheduler.requiredNetworkType(wifiOnly = false))
    }

    private fun waitUntil(tag: String, condition: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 5_000
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag")
            }
            Thread.sleep(25)
        }
    }
}
