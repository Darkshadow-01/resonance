package com.darkshadow.resonance.core

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.ResonanceCore
import uniffi.resonance.SnapshotSeekKind
import java.io.File

@RunWith(AndroidJUnit4::class)
class NativeCoreSmokeTest {
    @Test
    fun constructsRealCoreAndReadsVersionedSnapshots() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "uniffi-smoke-${System.nanoTime()}").apply { mkdirs() }
        val downloads = File(root, "downloads").apply { mkdirs() }
        val covers = File(root, "covers").apply { mkdirs() }
        val core = ResonanceCore.open(
            File(root, "resonance.sqlite").absolutePath,
            downloads.absolutePath,
            covers.absolutePath,
        )
        try {
            val versions = core.versions()
            assertEquals(versions.libraryVersion, core.librarySnapshot().version)
            assertEquals(versions.playbackVersion, core.playbackSnapshot().version)
            assertEquals(0, core.librarySnapshot().albumCount.toInt())
            assertEquals(SnapshotSeekKind.EXACT_LOCAL, core.playbackSnapshot().seekKind)
            assertNotEquals(0UL, core.audioEngineHandlePtr())

            core.pause()
            val afterPause = core.versions()
            assertEquals(versions.playbackVersion + 1UL, afterPause.playbackVersion)
            assertEquals(afterPause.playbackVersion, core.playbackSnapshot().version)
        } finally {
            core.close()
            root.deleteRecursively()
        }
    }
}
