package com.darkshadow.resonance.platform

import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class LoginLockoutStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private lateinit var store: LoginLockoutStore
    private val server = "http://127.0.0.1:4533"

    @Before
    fun setUp() {
        store = LoginLockoutStore(context)
        store.clearAll()
    }

    @Test
    fun locksAfterThreeFailuresWithExponentialBackoffAndPersistsAcrossInstances() {
        val start = 1_000_000L
        assertTrue(store.remainingLockoutMs(server, start) == 0L)
        assertEquals(0L, store.recordFailure(server, start))
        assertEquals(0L, store.recordFailure(server, start))
        assertEquals(30_000L, store.recordFailure(server, start))
        assertEquals(30_000L, store.remainingLockoutMs(server, start))
        assertEquals(0L, store.remainingLockoutMs(server, start + 30_000L))

        assertEquals(60_000L, store.recordFailure(server, start + 30_001L))
        assertEquals(120_000L, store.recordFailure(server, start + 90_002L))
        var elapsed = 90_003L
        var expected = 240_000L
        repeat(10) {
            assertEquals(expected, store.recordFailure(server, start + elapsed))
            elapsed += expected
            expected = (expected * 2).coerceAtMost(LoginLockoutStore.MAX_BACKOFF_MS)
        }
        assertEquals(
            LoginLockoutStore.MAX_BACKOFF_MS,
            LoginLockoutStore(context).recordFailure(server, start + elapsed),
        )
        // Persisted lockout blocks a fresh store instance until expiry.
        assertTrue(
            LoginLockoutStore(context).remainingLockoutMs(
                server,
                start + elapsed + LoginLockoutStore.MAX_BACKOFF_MS - 1,
            ) > 0L,
        )

        store.clear(server)
        assertEquals(0L, store.remainingLockoutMs(server, start + elapsed))
        assertEquals(0L, store.recordFailure(server, start + elapsed))
    }
}
