package com.darkshadow.resonance.features

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.test.hasScrollAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollToNode
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import com.darkshadow.resonance.platform.ServerCredentialStore
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.SnapshotDownloadState
import uniffi.resonance.SnapshotSyncPhase
import java.io.File

@RunWith(AndroidJUnit4::class)
class OfflineUiInstrumentationTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun offlineIndicatorShowsOnlyWhenOffline() {
        val online = mutableStateOf(false)
        composeRule.setContent {
            MaterialTheme { OfflineBanner(isOnline = online.value) }
        }
        composeRule.onNodeWithContentDescription("Offline indicator").assertExists()
        composeRule.onNodeWithText("Offline — showing synced catalog and Downloads").assertExists()
        composeRule.runOnIdle { online.value = true }
        composeRule.onNodeWithContentDescription("Offline indicator").assertDoesNotExist()
    }

    @Test
    fun offlineLibrarySearchesSyncedCatalogAndMarksUnavailableTracks() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "offline-ui-${System.nanoTime()}").apply { mkdirs() }
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        fun openClient() = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        val client = openClient()
        var reopened: CoreClient? = null
        try {
            client.bootstrap()
            val creds = client.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
                allowInsecure = true,
            )
            credentialStore.save(creds)
            client.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = client.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE
            }
            client.downloadTrack(creds.serverId, "tr-01-1")
            waitUntil("download complete") {
                client.library.value?.downloads?.any {
                    it.trackId == "tr-01-1" && it.state == SnapshotDownloadState.COMPLETE
                } == true
            }
            client.close()
            fixture.stop()

            val offline = openClient().also { reopened = it }
            offline.bootstrap()
            offline.restoreServer(requireNotNull(credentialStore.load()))

            composeRule.setContent {
                MaterialTheme {
                    LibraryFeatureScreen(offline, credentialStore, isOnline = false)
                }
            }
            waitUntil("offline album grid rendered") {
                composeRule.onAllNodesWithText("Album 01").fetchSemanticsNodes().isNotEmpty()
            }
            composeRule.onNodeWithText("Album 01").performClick()
            waitUntil("album detail opened") {
                composeRule.onAllNodesWithText("Back").fetchSemanticsNodes().isNotEmpty()
            }
            waitUntil("offline album tracks rendered") {
                composeRule.onAllNodesWithText("Track 1").fetchSemanticsNodes().isNotEmpty()
            }
            composeRule.onNodeWithText("Downloaded").assertExists()
            composeRule.onNodeWithText("Delete").assertExists()
            composeRule.onNode(hasScrollAction()).performScrollToNode(hasText("Track 2"))
            waitUntil("unavailable offline track rendered") {
                composeRule.onAllNodesWithText("Track 2").fetchSemanticsNodes().isNotEmpty()
            }
            composeRule.onNodeWithText("Unavailable offline").assertExists()

            composeRule.onNodeWithText("Back").performClick()
            waitUntil("search field rendered") {
                composeRule.onAllNodesWithText("Search synced catalog").fetchSemanticsNodes().isNotEmpty()
            }
            composeRule.onNodeWithText("Search synced catalog").performTextReplacement("Track 2")
            waitUntil("offline local search results rendered") {
                composeRule.onAllNodesWithText("Tracks").fetchSemanticsNodes().isNotEmpty() &&
                    composeRule.onAllNodesWithText("Track 2").fetchSemanticsNodes().isNotEmpty()
            }
            composeRule.onNodeWithText("Tracks").assertExists()
            assertTrue(
                composeRule.onAllNodesWithText("Unavailable offline")
                    .fetchSemanticsNodes().isNotEmpty(),
            )
        } finally {
            runCatching { reopened?.close() }
            runCatching { client.close() }
            runCatching { fixture.stop() }
            credentialStore.clear()
            root.deleteRecursively()
        }
    }

    private fun waitUntil(tag: String, timeoutMs: Long = 30_000, condition: () -> Boolean) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag")
            }
            Thread.sleep(25)
        }
    }
}
