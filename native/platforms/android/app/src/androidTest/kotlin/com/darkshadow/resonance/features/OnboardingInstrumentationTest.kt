package com.darkshadow.resonance.features

import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsEnabled
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.performTextReplacement
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import com.darkshadow.resonance.platform.OnboardingPath
import com.darkshadow.resonance.platform.OnboardingStatus
import com.darkshadow.resonance.platform.OnboardingStep
import com.darkshadow.resonance.platform.OnboardingStore
import com.darkshadow.resonance.platform.ServerCredentialStore
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.ServerCredentials
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import java.io.File

private val GIB = 1024UL * 1024UL * 1024UL

@RunWith(AndroidJUnit4::class)
class OnboardingInstrumentationTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun connectSyncDefaultsFinishPersistsAndQueuesTour() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "onboarding-flow-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        val prefsName = "onboarding-flow-${System.nanoTime()}"
        val onboardingStore = OnboardingStore(context, prefsName)
        try {
            composeRule.setContent {
                MaterialTheme {
                    OnboardingFeatureScreen(client, credentialStore, onboardingStore)
                }
            }
            composeRule.onNodeWithText("Welcome to Resonance Premium").assertExists()
            composeRule.onNodeWithText("Connect server").performScrollTo().performClick()

            composeRule.onNodeWithContentDescription("Server URL")
                .performTextReplacement(fixture.baseUrl)
            composeRule.onNodeWithContentDescription("Username")
                .performTextReplacement(FixtureSubsonicServer.USERNAME)
            composeRule.onNodeWithContentDescription("Password")
                .performTextReplacement(FixtureSubsonicServer.PASSWORD)
            composeRule.onNodeWithText("Test connection").performScrollTo().performClick()
            composeRule.onNodeWithText("Insecure Connection Warning").assertExists()
            composeRule.onNodeWithText("Connect anyway").performClick()
            waitForText("Connected to 127.0.0.1 over HTTP (unencrypted).")

            val saved = credentialStore.list()
            assertEquals(1, saved.size)
            assertEquals(fixture.baseUrl, saved.single().serverUrl)
            val rawBlob = context.getSharedPreferences(
                ServerCredentialStore.PREFS_NAME,
                android.content.Context.MODE_PRIVATE,
            ).getString(ServerCredentialStore.KEY_BLOB, null)!!
            assertFalse(rawBlob.contains(FixtureSubsonicServer.PASSWORD))
            assertFalse(rawBlob.contains(FixtureSubsonicServer.SALT))

            composeRule.onNodeWithText("Continue").performScrollTo().performClick()
            waitForText("Sync complete — library is ready")
            waitFor("finish enabled") {
                runCatching {
                    composeRule.onNodeWithText("Finish setup").assertIsEnabled()
                }.isSuccess
            }
            assertTrue(fixture.requestLog.contains("/rest/ping"))
            assertTrue(fixture.requestLog.contains("/rest/getArtists"))
            assertTrue(fixture.requestLog.contains("/rest/getAlbumList2"))

            composeRule.onNodeWithContentDescription("MP3 192 kbps")
                .performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Wi-Fi-only downloads")
                .performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Cache cap (GB)")
                .performScrollTo().performTextReplacement("12")
            composeRule.onNodeWithText("Save cap").performScrollTo().performClick()
            waitForText("Cache cap set to 12 GB.")
            composeRule.onNodeWithContentDescription("Require HTTPS")
                .performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Scrobbling")
                .performScrollTo().performClick()
            waitForText("Opted in — plays will be scrobbled once you finish setup.")
            waitFor("preferences applied") {
                val library = client.library.value
                library?.streamQuality == StreamQuality.Mp3Transcode(192u) &&
                    library.wifiOnlyDownloads == false &&
                    library.requireHttps == false &&
                    library.scrobbleEnabled == true &&
                    library.downloadStorageCapBytes == 12UL * GIB
            }

            composeRule.onNodeWithText("Finish setup").performScrollTo().performClick()
            waitFor("onboarding completed") {
                onboardingStore.state.value.status == OnboardingStatus.COMPLETED
            }
            assertTrue(onboardingStore.state.value.tourPending)
            assertTrue(onboardingStore.consumeTourPending())
            assertFalse(onboardingStore.consumeTourPending())
            assertEquals(
                OnboardingStatus.COMPLETED,
                OnboardingStore(context, prefsName).get().status,
            )
        } finally {
            runCatching { client.close() }
            runCatching { fixture.stop() }
            credentialStore.clear()
            context.getSharedPreferences(
                prefsName,
                android.content.Context.MODE_PRIVATE,
            ).edit().clear().commit()
            root.deleteRecursively()
        }
    }

    @Test
    fun failedAuthIsRedactedAndSyncFailureCanBeRetried() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "onboarding-retry-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        val prefsName = "onboarding-retry-${System.nanoTime()}"
        val onboardingStore = OnboardingStore(context, prefsName)
        try {
            composeRule.setContent {
                MaterialTheme {
                    OnboardingFeatureScreen(client, credentialStore, onboardingStore)
                }
            }
            composeRule.onNodeWithText("Connect server").performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Server URL")
                .performTextReplacement(fixture.baseUrl)
            composeRule.onNodeWithContentDescription("Username")
                .performTextReplacement(FixtureSubsonicServer.USERNAME)
            composeRule.onNodeWithContentDescription("Password")
                .performTextReplacement("wrong-password-secret")
            composeRule.onNodeWithText("Test connection").performScrollTo().performClick()
            composeRule.onNodeWithText("Connect anyway").performClick()
            waitFor("auth error shown") {
                hasText("Wrong username or password", substring = true) ||
                    hasText("failed", substring = true)
            }
            val errorText = allText()
            assertFalse(errorText.contains("wrong-password-secret"))
            assertFalse(errorText.contains(FixtureSubsonicServer.SALT))
            assertFalse(errorText.contains(fixture.expectedToken))

            composeRule.onNodeWithContentDescription("Password")
                .performScrollTo().performTextReplacement(FixtureSubsonicServer.PASSWORD)
            composeRule.onNodeWithText("Test connection").performScrollTo().performClick()
            composeRule.onNodeWithText("Connect anyway").performClick()
            waitForText("Connected to 127.0.0.1 over HTTP (unencrypted).")

            fixture.setSyncFailure(true)
            composeRule.onNodeWithText("Continue").performScrollTo().performClick()
            waitFor("sync failed state") {
                val library = client.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.FAILED
            }
            waitFor("failure UI rendered") {
                hasText("Sync failed:", substring = true)
            }
            composeRule.onNodeWithText("Finish setup").performScrollTo().assertIsNotEnabled()
            Thread.sleep(150)
            fixture.setSyncFailure(false)
            composeRule.onNodeWithText("Retry sync").performScrollTo().performClick()
            waitForText("Sync complete — library is ready")
            composeRule.onNodeWithText("Finish setup").performScrollTo().assertIsEnabled()
        } finally {
            runCatching { client.close() }
            runCatching { fixture.stop() }
            credentialStore.clear()
            context.getSharedPreferences(
                prefsName,
                android.content.Context.MODE_PRIVATE,
            ).edit().clear().commit()
            root.deleteRecursively()
        }
    }

    @Test
    fun savedServerReconnectAndPublicHttpGates() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "onboarding-saved-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        val prefsName = "onboarding-saved-${System.nanoTime()}"
        val onboardingStore = OnboardingStore(context, prefsName)
        try {
            val saved = ServerCredentials(
                serverId = "${fixture.baseUrl.trimEnd('/')}::${FixtureSubsonicServer.USERNAME}",
                serverUrl = fixture.baseUrl,
                username = FixtureSubsonicServer.USERNAME,
                tokenHex = fixture.expectedToken,
                salt = FixtureSubsonicServer.SALT,
            )
            credentialStore.save(saved)
            onboardingStore.update {
                it.copy(
                    step = OnboardingStep.CONNECT,
                    path = OnboardingPath.SERVER,
                )
            }
            composeRule.setContent {
                MaterialTheme {
                    OnboardingFeatureScreen(client, credentialStore, onboardingStore)
                }
            }
            composeRule.onNodeWithContentDescription(
                "Saved server ${saved.username} at ${saved.serverUrl}",
            ).assertExists()
            composeRule.onNodeWithContentDescription(
                "Saved server ${saved.username} at ${saved.serverUrl}",
            ).performClick()

            composeRule.onNodeWithContentDescription("Server URL")
                .performScrollTo().performTextReplacement("http://music.example.com")
            fixture.requestLog.clear()
            composeRule.onNodeWithText("Test connection").performScrollTo().performClick()
            waitFor("public HTTP blocked") {
                hasText("HTTPS is required: this is a public host", substring = true)
            }
            assertTrue(fixture.requestLog.isEmpty())

            composeRule.onNodeWithContentDescription("Require HTTPS")
                .performScrollTo().performClick()
            waitFor("require https toggle persisted") {
                client.library.value?.requireHttps == false
            }
            composeRule.onNodeWithText("Test connection").performScrollTo().performClick()
            composeRule.onNodeWithText("Public HTTP Server").assertExists()
            composeRule.onNodeWithContentDescription("Hostname")
                .performScrollTo().performTextReplacement("wrong.example.com")
            composeRule.onNodeWithText("Connect Over HTTP").performScrollTo().performClick()
            composeRule.onNodeWithText(
                "Type “music.example.com” exactly to continue over HTTP.",
            ).assertExists()
            assertTrue(fixture.requestLog.isEmpty())

            // Restore Require HTTPS and reconnect the saved server without re-entering a password.
            composeRule.onNodeWithText("Go back").performScrollTo().performClick()
            composeRule.onNodeWithContentDescription("Require HTTPS")
                .performScrollTo().performClick()
            waitFor("require https restored") {
                client.library.value?.requireHttps == true
            }
            composeRule.onNodeWithContentDescription(
                "Saved server ${saved.username} at ${saved.serverUrl}",
            ).performScrollTo().performClick()
            composeRule.onNodeWithText("Test connection").performScrollTo().performClick()
            composeRule.onNodeWithText("Connect anyway").performClick()
            waitForText("Connected to 127.0.0.1 over HTTP (unencrypted).")
            assertTrue(fixture.requestLog.count { it == "/rest/ping" } >= 1)
            assertEquals(1, credentialStore.list().size)
            assertEquals(saved.serverUrl, credentialStore.load()?.serverUrl)
        } finally {
            runCatching { client.close() }
            runCatching { fixture.stop() }
            credentialStore.clear()
            context.getSharedPreferences(
                prefsName,
                android.content.Context.MODE_PRIVATE,
            ).edit().clear().commit()
            root.deleteRecursively()
        }
    }

    @Test
    fun welcomeOffersDemoLibraryAndSkipRestoresReplayState() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "onboarding-skip-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        val prefsName = "onboarding-skip-${System.nanoTime()}"
        val onboardingStore = OnboardingStore(context, prefsName)
        try {
            composeRule.setContent {
                MaterialTheme {
                    OnboardingFeatureScreen(client, credentialStore, onboardingStore)
                }
            }
            composeRule.onNodeWithText("Open demo library").performScrollTo().assertExists()
            composeRule.onNodeWithText("Skip for now").performScrollTo().performClick()
            waitFor("skipped persisted") {
                OnboardingStore(context, prefsName).get().status == OnboardingStatus.SKIPPED
            }
            onboardingStore.replay()
            val replayed = OnboardingStore(context, prefsName).get()
            assertEquals(OnboardingStatus.PENDING, replayed.status)
            assertEquals(OnboardingStep.WELCOME, replayed.step)
        } finally {
            runCatching { client.close() }
            credentialStore.clear()
            context.getSharedPreferences(prefsName, android.content.Context.MODE_PRIVATE)
                .edit().clear().commit()
            root.deleteRecursively()
        }
    }

    @Test
    fun demoLibraryEntersReadySyncAndPersistsCompletedDemoPath() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "onboarding-demo-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        val prefsName = "onboarding-demo-${System.nanoTime()}"
        val onboardingStore = OnboardingStore(context, prefsName)
        try {
            composeRule.setContent {
                MaterialTheme {
                    OnboardingFeatureScreen(client, credentialStore, onboardingStore)
                }
            }
            composeRule.onNodeWithText("Open demo library").performScrollTo().performClick()
            waitForText("Sync complete — library is ready")
            composeRule.onNodeWithText("Finish setup").performScrollTo().assertIsEnabled().performClick()
            waitFor("onboarding completed") {
                onboardingStore.state.value.status == OnboardingStatus.COMPLETED
            }
            val persisted = OnboardingStore(context, prefsName).get()
            assertEquals(OnboardingStatus.COMPLETED, persisted.status)
            assertEquals(OnboardingPath.DEMO, persisted.path)
            assertEquals(OnboardingStep.SYNC, persisted.step)
            assertTrue(credentialStore.list().isEmpty())
            // App restart keeps the demo path selected.
            assertEquals(OnboardingPath.DEMO, OnboardingStore(context, prefsName).get().path)
        } finally {
            runCatching { client.close() }
            credentialStore.clear()
            context.getSharedPreferences(prefsName, android.content.Context.MODE_PRIVATE)
                .edit().clear().commit()
            root.deleteRecursively()
        }
    }

    @Test
    fun persistedPrivateHttpAckSkipsWarningOnSavedServerReconnect() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "onboarding-ack-${System.nanoTime()}").apply { mkdirs() }
        val client = newClient(root)
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        val prefsName = "onboarding-ack-${System.nanoTime()}"
        val onboardingStore = OnboardingStore(context, prefsName)
        try {
            val acked = client.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                "acktestsalt12345",
                true,
            )
            assertTrue(client.serverAllowInsecure(acked.serverId))
            credentialStore.save(acked)
            onboardingStore.update {
                it.copy(step = OnboardingStep.CONNECT, path = OnboardingPath.SERVER)
            }
            composeRule.setContent {
                MaterialTheme {
                    OnboardingFeatureScreen(client, credentialStore, onboardingStore)
                }
            }
            composeRule.onNodeWithContentDescription(
                "Saved server ${acked.username} at ${acked.serverUrl}",
            ).performScrollTo().performClick()
            fixture.requestLog.clear()
            composeRule.onNodeWithText("Test connection").performScrollTo().performClick()
            waitForText("Connected to 127.0.0.1 over HTTP (unencrypted).")
            assertFalse(hasText("Insecure Connection Warning"))
            assertTrue(fixture.requestLog.any { it == "/rest/ping" })
        } finally {
            runCatching { client.close() }
            runCatching { fixture.stop() }
            credentialStore.clear()
            context.getSharedPreferences(prefsName, android.content.Context.MODE_PRIVATE)
                .edit().clear().commit()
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

    private fun hasText(text: String, substring: Boolean = false): Boolean =
        composeRule.onAllNodesWithText(text, substring = substring)
            .fetchSemanticsNodes().isNotEmpty()

    private fun allText(): String {
        val nodes = composeRule.onAllNodes(
            androidx.compose.ui.test.hasText("", substring = true),
        ).fetchSemanticsNodes()
        return nodes.joinToString("\n") { node ->
            node.config.getOrNull(SemanticsProperties.Text)
                ?.joinToString(" ") { it.text }
                .orEmpty()
        }
    }

    private fun waitForText(text: String, timeoutMs: Long = 30_000) {
        waitFor(text, timeoutMs) { hasText(text) }
    }

    private fun waitFor(tag: String, timeoutMs: Long = 30_000, condition: () -> Boolean) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag\nVisible text:\n${allText()}")
            }
            Thread.sleep(25)
        }
    }
}
