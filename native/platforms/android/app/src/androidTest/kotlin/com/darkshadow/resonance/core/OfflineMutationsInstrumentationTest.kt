package com.darkshadow.resonance.core

import android.database.sqlite.SQLiteDatabase
import android.os.ParcelFileDescriptor
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.fixture.FixtureSubsonicServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.SnapshotSyncPhase
import java.io.File

@RunWith(AndroidJUnit4::class)
class OfflineMutationsInstrumentationTest {
    @Test
    fun mutationsPersistAcrossRestartFlushOnceAndSurfaceConflicts() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val fixture = FixtureSubsonicServer()
        val root = File(context.cacheDir, "offline-mutations-${System.nanoTime()}").apply { mkdirs() }
        fun openClient() = CoreClient(
            dbFile = File(root, "resonance.sqlite"),
            downloadsDir = File(root, "downloads"),
            coversDir = File(root, "covers"),
        )
        val core = openClient()
        try {
            core.bootstrap()
            val creds = core.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
                allowInsecure = true,
            )
            core.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = core.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE
            }

            fixture.setOffline(true)
            val serverId = creds.serverId
            core.setTrackStarred(serverId, "tr-01-1", true)
            core.setTrackRating(serverId, "tr-01-1", 4)
            core.scrobbleTrack(serverId, "tr-01-1", 1_700_000_000_000L)
            val localPlaylist = core.createPlaylist(
                serverId,
                "OfflineMix",
                listOf("tr-01-1", "tr-01-2"),
            )
            assertTrue(localPlaylist.startsWith("local-"))
            core.addPlaylistTrack(serverId, localPlaylist, "tr-01-2")
            core.removePlaylistTrack(serverId, localPlaylist, 0)

            waitUntil("six offline mutations queued") {
                core.library.value?.outboxPending == 6UL
            }
            val localTracks = core.albumTracks(serverId, "al-01")
            val firstTrack = localTracks.first { it.id == "tr-01-1" }
            assertTrue(firstTrack.starred)
            assertEquals(4.toUByte(), firstTrack.rating)

            core.close()
            val reopened = openClient()
            try {
                reopened.bootstrap()
                reopened.restoreServer(creds)
                waitUntil("pending outbox restored after restart") {
                    reopened.library.value?.outboxPending == 6UL
                }
                val restoredTrack = reopened.albumTracks(serverId, "al-01")
                    .first { it.id == "tr-01-1" }
                assertTrue(restoredTrack.starred)
                assertEquals(4.toUByte(), restoredTrack.rating)

                // Reconnect with an apply-then-503 once on an idempotent star to
                // prove transient retry is safe under standard Subsonic semantics.
                fixture.setOffline(false)
                fixture.setApplyThenFailOnce(true)
                val first = reopened.flushOutbox(serverId, ignoreBackoff = true)
                assertEquals(0UL, first.applied)
                assertEquals(1UL, first.retried)
                assertEquals(6UL, first.pending)
                val second = reopened.flushOutbox(serverId, ignoreBackoff = true)
                assertEquals(6UL, second.applied)
                assertEquals(0UL, second.pending)
                assertEquals(0UL, second.failedTotal)

                val starRequests = fixture.mutationRequestLog.filter {
                    it.endpoint == "star" && it.params["id"] == "tr-01-1"
                }
                assertEquals(2, starRequests.size)
                assertTrue(
                    fixture.mutationRequestLog.all { !it.params.containsKey("idempotencyKey") },
                )
                assertEquals(7, fixture.appliedMutations.size)
                assertEquals(2, fixture.appliedMutations.count { it.endpoint == "star" })
                assertEquals(1, fixture.appliedMutations.count { it.endpoint == "setRating" })
                assertTrue(fixture.appliedMutations.any { it.endpoint == "scrobble" })
                val addMutation = fixture.appliedMutations.first { it.params.containsKey("songIdToAdd") }
                assertEquals("pl-remote-1", addMutation.params["playlistId"])
                assertEquals("tr-01-2", addMutation.params["songIdToAdd"])
                val removeMutation = fixture.appliedMutations.first { it.params.containsKey("songIndexToRemove") }
                assertEquals("pl-remote-1", removeMutation.params["playlistId"])
                assertEquals("0", removeMutation.params["songIndexToRemove"])

                waitUntil("outbox clears after flush") {
                    reopened.library.value?.outboxPending == 0UL
                }
                val db = SQLiteDatabase.openDatabase(
                    File(root, "resonance.sqlite").absolutePath,
                    null,
                    SQLiteDatabase.OPEN_READONLY,
                )
                try {
                    db.rawQuery("SELECT id FROM playlists WHERE server_id = ?", arrayOf(serverId)).use { cursor ->
                        assertTrue(cursor.moveToFirst())
                        assertEquals("pl-remote-1", cursor.getString(0))
                    }
                } finally {
                    db.close()
                }

                // Conflict: local optimistic edit is retained, error visible, no server apply.
                fixture.setConflict(true)
                reopened.setTrackStarred(serverId, "tr-01-1", false)
                val conflicted = reopened.flushOutbox(serverId, ignoreBackoff = true)
                assertEquals(1UL, conflicted.failed)
                assertEquals(1UL, conflicted.failedTotal)
                assertEquals(0UL, conflicted.pending)
                val failedSnap = reopened.library.value!!
                assertEquals(1UL, failedSnap.outboxFailed)
                assertTrue(failedSnap.outboxLastError?.contains("conflict") == true)
                val locallyUnstarred = reopened.albumTracks(serverId, "al-01")
                    .first { it.id == "tr-01-1" }
                assertEquals(false, locallyUnstarred.starred)
                assertEquals(7, fixture.appliedMutations.size)

                fixture.setConflict(false)
                assertEquals(1UL, reopened.retryFailedMutations(serverId))
                val recovered = reopened.flushOutbox(serverId, ignoreBackoff = true)
                assertEquals(1UL, recovered.applied)
                assertEquals(0UL, recovered.failedTotal)
                val recoveredSnap = reopened.library.value!!
                assertEquals(0UL, recoveredSnap.outboxFailed)
                assertNull(recoveredSnap.outboxLastError)
                assertEquals(8, fixture.appliedMutations.size)
            } finally {
                reopened.close()
            }
        } finally {
            runCatching { core.close() }
            fixture.stop()
            root.deleteRecursively()
        }
    }

    @Test
    fun reconnectAndForegroundFlushThroughApplicationBridge() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val app = context.applicationContext as ResonanceApplication
        val core = app.coreClient
        val fixture = FixtureSubsonicServer()
        val credentialStore = app.credentialStore
        var airplaneEnabled = false
        try {
            val creds = core.connectServerWithInsecure(
                fixture.baseUrl,
                FixtureSubsonicServer.USERNAME,
                FixtureSubsonicServer.PASSWORD,
                FixtureSubsonicServer.SALT,
                allowInsecure = true,
            )
            credentialStore.save(creds)
            core.startLibrarySync(creds)
            waitUntil("library sync complete") {
                val library = core.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE
            }
            val artistsRequestsBeforeReconnect =
                fixture.requestLog.count { it == "/rest/getArtists" }

            // Offline: airplane mode plus fixture rejecting mutations.
            setAirplaneMode(instrumentation, true)
            airplaneEnabled = true
            fixture.setOffline(true)
            core.setTrackStarred(creds.serverId, "tr-01-1", true)
            waitUntil("offline star queued") {
                core.library.value?.outboxPending == 1UL
            }

            // Connectivity restored: NetworkCallback triggers app -> core flush automatically.
            fixture.setOffline(false)
            setAirplaneMode(instrumentation, false)
            airplaneEnabled = false
            waitUntil("network regain flushes outbox", timeoutMs = 15_000, diagnostic = {
                "pending=${core.library.value?.outboxPending} failed=${core.library.value?.outboxFailed} " +
                    "applied=${fixture.appliedMutations.map { it.endpoint }}"
            }) {
                val library = core.library.value
                library != null &&
                    library.outboxPending == 0UL &&
                    library.outboxFailed == 0UL &&
                    fixture.appliedMutations.any { it.endpoint == "star" }
            }
            waitUntil("reconnect sync reconciles catalog", timeoutMs = 15_000, diagnostic = {
                val library = core.library.value
                "syncing=${library?.syncing} phase=${library?.syncPhase} " +
                    "error=${library?.syncError} artists=${fixture.requestLog.count { it == "/rest/getArtists" }}"
            }) {
                val library = core.library.value
                library != null &&
                    !library.syncing &&
                    library.syncPhase == SnapshotSyncPhase.COMPLETE &&
                    fixture.requestLog.count { it == "/rest/getArtists" } >
                    artistsRequestsBeforeReconnect
            }

            // Foreground path uses the same requestOutboxFlush entrypoint as onResume.
            fixture.setOffline(true)
            core.setTrackRating(creds.serverId, "tr-01-1", 5)
            waitUntil("foreground rating queued") {
                core.library.value?.outboxPending == 1UL
            }
            fixture.setOffline(false)
            app.requestOutboxFlush()
            waitUntil("foreground flushes outbox", timeoutMs = 10_000, diagnostic = {
                "pending=${core.library.value?.outboxPending} applied=${fixture.appliedMutations.map { it.endpoint }}"
            }) {
                core.library.value?.outboxPending == 0UL &&
                    fixture.appliedMutations.any { it.endpoint == "setRating" }
            }
            assertEquals(1, fixture.appliedMutations.count { it.endpoint == "setRating" })
        } finally {
            if (airplaneEnabled) {
                runCatching { setAirplaneMode(instrumentation, false) }
            }
            runCatching { fixture.stop() }
            runCatching { credentialStore.clear() }
        }
    }

    private fun setAirplaneMode(instrumentation: android.app.Instrumentation, enabled: Boolean) {
        val action = if (enabled) "enable" else "disable"
        val pfd = instrumentation.uiAutomation
            .executeShellCommand("cmd connectivity airplane-mode $action")
        ParcelFileDescriptor.AutoCloseInputStream(pfd).use { it.readBytes() }
        Thread.sleep(750)
    }

    private fun waitUntil(
        tag: String,
        timeoutMs: Long = 10_000,
        diagnostic: () -> String = { "" },
        condition: () -> Boolean,
    ) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag (${diagnostic()})")
            }
            Thread.sleep(25)
        }
    }
}
