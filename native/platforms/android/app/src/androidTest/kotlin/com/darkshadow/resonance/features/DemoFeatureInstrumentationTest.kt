package com.darkshadow.resonance.features

import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.core.CoreClient
import uniffi.resonance.SnapshotPlaybackPhase
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File

@RunWith(AndroidJUnit4::class)
class DemoFeatureInstrumentationTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun demoLibraryGeneratesLocalTracksAndStartsPlayback() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val demoDir = File(context.filesDir, "resonance_demo")
        demoDir.deleteRecursively()
        val root = File(context.cacheDir, "demo-library-${System.nanoTime()}").apply { mkdirs() }
        val client = CoreClient(root.resolve("resonance.sqlite"), root.resolve("downloads"), root.resolve("covers"))
        client.bootstrap()
        var exited = false
        try {
            composeRule.setContent {
                MaterialTheme {
                    DemoFeatureScreen(core = client, onExitDemo = { exited = true })
                }
            }
            composeRule.onNodeWithText("Demo library").assertExists()
            composeRule.waitUntil(timeoutMillis = 5_000) {
                composeRule.onAllNodesWithContentDescription("Play Tidal Rooms")
                    .fetchSemanticsNodes().isNotEmpty()
            }
            composeRule.onNodeWithContentDescription("Play Tidal Rooms")
                .assertExists()
                .performClick()
            val deadline = System.currentTimeMillis() + 10_000
            while (run {
                    val snap = client.playback.value
                    snap?.title != "Tidal Rooms" || snap.phase != SnapshotPlaybackPhase.PLAYING
                }) {
                if (System.currentTimeMillis() >= deadline) {
                    throw AssertionError("timed out waiting for demo playback: ${client.playback.value}")
                }
                Thread.sleep(25)
            }
            val files = ensureDemoFiles(context)
            assertEquals(DEMO_TRACKS.size, files.size)
            assertTrue(files.all { (_, file) -> file.exists() && file.length() > 44L })
            composeRule.onNodeWithText("Pause").assertExists()
            composeRule.onNodeWithText("Exit demo").performClick()
            composeRule.waitUntil(timeoutMillis = 5_000) { exited }
            assertTrue(exited)
        } finally {
            runCatching { client.close() }
            demoDir.deleteRecursively()
            root.deleteRecursively()
        }
    }
}
