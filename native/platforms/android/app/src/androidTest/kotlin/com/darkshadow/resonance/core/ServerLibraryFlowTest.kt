package com.darkshadow.resonance.core

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import com.darkshadow.resonance.platform.ServerCredentialStore
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.FfiException
import uniffi.resonance.SnapshotSyncPhase
import java.io.File

@RunWith(AndroidJUnit4::class)
class ServerLibraryFlowTest {
    @Test
    fun connectSyncPageTwoAndRestoreFromKeystoreBackedSqlite() = runBlocking {
        val fixture = FixtureSubsonicServer()
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val root = File(context.cacheDir, "server-flow-${System.nanoTime()}").apply { mkdirs() }
        val credentialStore = ServerCredentialStore(context).apply { clear() }
        val client = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        try {
            client.bootstrap()

            // Wrong password surfaces a safe error without leaking secrets.
            try {
                client.connectServer(
                    fixture.baseUrl,
                    FixtureSubsonicServer.USERNAME,
                    "wrong-password",
                    FixtureSubsonicServer.SALT,
                )
                fail("bad password should fail")
            } catch (error: FfiException.Failure) {
                assertFalse(error.detail.contains("wrong-password"))
                assertFalse(error.detail.contains(FixtureSubsonicServer.SALT))
                assertEquals("Auth", error.code)
            }

            val creds = client.connectServer(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
            )
            assertEquals(fixture.expectedToken, creds.tokenHex)
            assertEquals(fixture.baseUrl, creds.serverUrl)
            credentialStore.save(creds)
            val vaulted = requireNotNull(credentialStore.load())
            assertEquals(creds.serverId, vaulted.serverId)

            client.startLibrarySync(vaulted)
            val synced = withTimeout(15_000) {
                client.library.first { state ->
                    state != null &&
                        !state.syncing &&
                        state.syncPhase == SnapshotSyncPhase.COMPLETE
                }
            }
            assertNotNull(synced)
            assertEquals(FixtureSubsonicServer.ALBUM_COUNT.toULong(), synced!!.albumCount)
            assertEquals((FixtureSubsonicServer.ALBUM_COUNT * 2).toULong(), synced.trackCount)

            val coverUrl = client.coverArtUrl("al-01", 256)
            assertNotNull(coverUrl)
            assertTrue(coverUrl!!.contains("/rest/getCoverArt"))
            assertTrue(coverUrl.contains("size=256"))

            // Paged UI data layer loads page 2 from SQLite through keyset cursor.
            val pager = AlbumPager(client, creds.serverId, pageSize = 12)
            pager.refresh()
            val page1 = pager.state.value
            assertEquals(12, page1.items.size)
            assertEquals("Album 01", page1.items.first().name)
            assertNotNull(page1.nextCursor)
            pager.loadNextPage()
            val page2 = pager.state.value
            assertEquals(24, page2.items.size)
            assertEquals("Album 13", page2.items[12].name)
            assertEquals(page2.items.map { it.id }.distinct().size, page2.items.size)
            assertNotNull(page2.nextCursor)

            // Fixture cover art endpoint is reachable with the URL built by core.
            val connection = java.net.URL(coverUrl).openConnection() as java.net.HttpURLConnection
            try {
                assertEquals(200, connection.responseCode)
                assertTrue(connection.contentType.startsWith("image/png"))
                assertTrue(connection.inputStream.readBytes().isNotEmpty())
            } finally {
                connection.disconnect()
            }

            client.close()

            // Reopen offline: credentials restore from Keystore vault, rows stay in SQLite.
            fixture.stop()
            val reopened = CoreClient(
                dbFile = File(root, "resonance.sqlite"),
                downloadsDir = File(root, "downloads"),
                coversDir = File(root, "covers"),
            )
            try {
                reopened.bootstrap()
                reopened.restoreServer(requireNotNull(credentialStore.load()))
                val restored = withTimeout(5_000) {
                    reopened.library.first { it != null && it.albumCount == FixtureSubsonicServer.ALBUM_COUNT.toULong() }
                }
                assertEquals(FixtureSubsonicServer.ALBUM_COUNT.toULong(), restored!!.albumCount)
                assertEquals((FixtureSubsonicServer.ALBUM_COUNT * 2).toULong(), restored.trackCount)
                val offlinePager = AlbumPager(reopened, creds.serverId, pageSize = 12)
                offlinePager.refresh()
                offlinePager.loadNextPage()
                assertEquals(24, offlinePager.state.value.items.size)
                assertEquals("Album 13", offlinePager.state.value.items[12].name)
            } finally {
                reopened.close()
            }
        } finally {
            runCatching { client.close() }
            fixture.stop()
            credentialStore.clear()
            root.deleteRecursively()
        }
    }
}
