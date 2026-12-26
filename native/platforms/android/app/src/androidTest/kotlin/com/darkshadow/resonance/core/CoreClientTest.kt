package com.darkshadow.resonance.core

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.SnapshotSeekKind
import java.io.File

@RunWith(AndroidJUnit4::class)
class CoreClientTest {
    @Test
    fun coreVersionBumpUpdatesOnlyMatchingSnapshotFlow() = runBlocking {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "core-client-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        try {
            client.bootstrap()
            val initialPlayback = requireNotNull(client.playback.value)
            val initialLibrary = requireNotNull(client.library.value)
            assertEquals(SnapshotSeekKind.EXACT_LOCAL, initialPlayback.seekKind)

            val updatedPlayback = async(Dispatchers.Default) {
                withTimeout(5_000) {
                    client.playback.first { it != null && it.version > initialPlayback.version }
                }
            }
            client.play()
            val updated = requireNotNull(updatedPlayback.await())
            assertEquals(initialPlayback.version + 1UL, updated.version)
            assertTrue(updated.isPlaying)
            assertSame(initialLibrary, client.library.value)
        } finally {
            client.close()
            root.deleteRecursively()
        }
    }
}
