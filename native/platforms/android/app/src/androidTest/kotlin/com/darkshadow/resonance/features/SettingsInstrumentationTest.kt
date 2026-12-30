package com.darkshadow.resonance.features

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsOff
import androidx.compose.ui.test.assertIsOn
import androidx.compose.ui.test.assertIsSelected
import androidx.compose.ui.test.assertTextContains
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.platform.TourState
import com.darkshadow.resonance.platform.TourStatus
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.StreamQuality
import java.io.File

private val GIB_BYTES = 1024UL * 1024UL * 1024UL

@RunWith(AndroidJUnit4::class)
class SettingsInstrumentationTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun settingsShowSpecDefaults() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "settings-defaults-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        try {
            composeRule.setContent {
                MaterialTheme { SettingsFeatureScreen(client) }
            }
            waitForSettings()
            composeRule.onNodeWithContentDescription("Original").assertIsSelected()
            composeRule.onNodeWithContentDescription("Wi-Fi-only downloads").assertIsOn()
            composeRule.onNodeWithContentDescription("Require HTTPS").assertIsOn()
            composeRule.onNodeWithContentDescription("Scrobble plays").assertIsOff()
            composeRule.onNodeWithContentDescription("Cache cap (GB)").assertTextContains("10")
        } finally {
            runCatching { client.close() }
            root.deleteRecursively()
        }
    }

    @Test
    fun replayOnboardingButtonInvokesCallback() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "settings-replay-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        var replayRequested = false
        try {
            composeRule.setContent {
                MaterialTheme {
                    SettingsFeatureScreen(client, onReplayOnboarding = { replayRequested = true })
                }
            }
            waitForSettings()
            composeRule.onNodeWithText("Replay onboarding").performScrollTo().performClick()
            assertEquals(true, replayRequested)
        } finally {
            runCatching { client.close() }
            root.deleteRecursively()
        }
    }

    @Test
    fun replayAndResumeTourEntriesWorkWithoutOnboardingState() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "settings-tour-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        val tourState = mutableStateOf(TourState())
        var replayRequested = false
        var resumeRequested = false
        try {
            composeRule.setContent {
                val state by tourState
                MaterialTheme {
                    SettingsFeatureScreen(
                        client,
                        tourState = state,
                        onReplayTour = { replayRequested = true },
                        onResumeTour = { resumeRequested = true },
                    )
                }
            }
            waitForSettings()
            composeRule.onNodeWithText("Replay tour").performScrollTo().performClick()
            assertEquals(true, replayRequested)
            // With no paused/skipped tour, only Replay is offered.
            composeRule.onNodeWithText("Resume tour", substring = true).assertDoesNotExist()

            tourState.value = TourState(TourStatus.SKIPPED, 2)
            composeRule.waitForIdle()
            composeRule.onNodeWithText("Resume tour · step 3 of 5")
                .performScrollTo()
                .performClick()
            assertEquals(true, resumeRequested)
        } finally {
            runCatching { client.close() }
            root.deleteRecursively()
        }
    }

    @Test
    fun settingsEditsPersistAcrossRestart() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "settings-edits-${System.nanoTime()}").apply { mkdirs() }
        val dbFile = File(root, "resonance.sqlite")
        val downloadsDir = File(root, "downloads")
        val coversDir = File(root, "covers")
        val first = newClient(root)
        val clientState = mutableStateOf(first)
        var current = first
        try {
            composeRule.setContent {
                val active by clientState
                MaterialTheme {
                    key(active) { SettingsFeatureScreen(active) }
                }
            }
            waitForSettings()

            composeRule.onNodeWithContentDescription("MP3 192 kbps").performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Wi-Fi-only downloads").performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Cache cap (GB)").performScrollTo().performTextReplacement("12")
            composeRule.onNodeWithText("Save cap").performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Require HTTPS").performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Scrobble plays").performScrollTo().performClick()

            val transcode = StreamQuality.Mp3Transcode(192u)
            waitUntil("edits persisted to core") {
                val library = current.library.value
                library != null &&
                    library.streamQuality == transcode &&
                    !library.wifiOnlyDownloads &&
                    !library.requireHttps &&
                    library.scrobbleEnabled &&
                    library.downloadStorageCapBytes == 12UL * GIB_BYTES
            }

            current.close()
            current = CoreClient(dbFile, downloadsDir, coversDir)
            current.bootstrap()
            val reopened = current
            composeRule.runOnIdle { clientState.value = reopened }
            waitUntil("restarted settings rendered") {
                reopened.library.value?.streamQuality == transcode
            }

            composeRule.onNodeWithContentDescription("MP3 192 kbps").assertIsSelected()
            composeRule.onNodeWithContentDescription("Wi-Fi-only downloads").assertIsOff()
            composeRule.onNodeWithContentDescription("Require HTTPS").assertIsOff()
            composeRule.onNodeWithContentDescription("Scrobble plays").assertIsOn()
            composeRule.onNodeWithContentDescription("Cache cap (GB)").assertTextContains("12")
            assertEquals(12UL * GIB_BYTES, reopened.library.value?.downloadStorageCapBytes)
        } finally {
            runCatching { current.close() }
            root.deleteRecursively()
        }
    }

    private fun newClient(root: File): CoreClient {
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        client.bootstrap()
        return client
    }

    private fun waitForSettings() {
        waitUntil("settings screen rendered") {
            runCatching {
                composeRule
                    .onNodeWithContentDescription("Wi-Fi-only downloads")
                    .fetchSemanticsNode()
            }.isSuccess
        }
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
