package com.darkshadow.resonance.platform

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.ServerCredentials

@RunWith(AndroidJUnit4::class)
class ServerCredentialStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var store: ServerCredentialStore

    @Before
    fun setUp() {
        store = ServerCredentialStore(context)
        store.clear()
    }

    @Test
    fun credentialsRoundTripEncryptedThroughAndroidKeystoreVault() {
        val credentials = ServerCredentials(
            serverId = "http://example.test::user",
            serverUrl = "http://example.test",
            username = "vault-user",
            tokenHex = "0123456789abcdef0123456789abcdef",
            salt = "vault-salt",
        )
        store.save(credentials)

        val raw = context
            .getSharedPreferences(ServerCredentialStore.PREFS_NAME, android.content.Context.MODE_PRIVATE)
            .getString(ServerCredentialStore.KEY_BLOB, null)
        assertNotNull(raw)
        assertFalse(raw!!.contains("vault-user"))
        assertFalse(raw.contains(credentials.tokenHex))
        assertFalse(raw.contains(credentials.salt))
        assertFalse(raw.contains(credentials.serverUrl))
        assertTrue(raw.contains(':'))

        val loaded = store.load()
        assertNotNull(loaded)
        assertEquals(credentials.serverId, loaded!!.serverId)
        assertEquals(credentials.serverUrl, loaded.serverUrl)
        assertEquals(credentials.username, loaded.username)
        assertEquals(credentials.tokenHex, loaded.tokenHex)
        assertEquals(credentials.salt, loaded.salt)

        store.clear()
        assertNull(store.load())
    }

    @Test
    fun savedServersListUpsertsMostRecentFirstWithoutExposingCiphertext() {
        val first = ServerCredentials(
            serverId = "http://one.test::alice",
            serverUrl = "http://one.test",
            username = "alice",
            tokenHex = "11111111111111111111111111111111",
            salt = "salt-one",
        )
        val second = ServerCredentials(
            serverId = "https://two.test::bob",
            serverUrl = "https://two.test",
            username = "bob",
            tokenHex = "22222222222222222222222222222222",
            salt = "salt-two",
        )
        val refreshed = first.copy(tokenHex = "33333333333333333333333333333333")
        store.save(first)
        store.save(second)
        assertEquals(listOf(second, first), store.list())
        assertEquals(second, store.load())

        store.save(refreshed)
        assertEquals(listOf(refreshed, second), store.list())
        assertEquals(refreshed, store.load())
        val raw = context
            .getSharedPreferences(ServerCredentialStore.PREFS_NAME, android.content.Context.MODE_PRIVATE)
            .getString(ServerCredentialStore.KEY_BLOB, null)!!
        for (secret in listOf("alice", "bob", "one.test", "two.test", refreshed.tokenHex, "salt-one")) {
            assertFalse(raw.contains(secret))
        }
        store.clear()
        assertTrue(store.list().isEmpty())
    }

    @Test
    fun corruptEnvelopeSurfacesRestoreFailureInsteadOfSignedOut() {
        val prefs = context.getSharedPreferences(
            ServerCredentialStore.PREFS_NAME,
            android.content.Context.MODE_PRIVATE,
        )
        prefs.edit().putString(ServerCredentialStore.KEY_BLOB, "not-a-valid-envelope").commit()
        try {
            store.load()
            fail("corrupt credentials must not load as null")
        } catch (expected: IllegalStateException) {
            assertTrue(expected.message!!.contains("credentials"))
        } finally {
            prefs.edit().remove(ServerCredentialStore.KEY_BLOB).commit()
        }
    }
}
