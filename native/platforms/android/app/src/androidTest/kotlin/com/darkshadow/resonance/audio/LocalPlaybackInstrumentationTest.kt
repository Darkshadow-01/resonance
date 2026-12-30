package com.darkshadow.resonance.audio

import android.content.ComponentName
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.app.ResonanceApplication
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import uniffi.resonance.LocalTrackInput
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotRepeatMode
import uniffi.resonance.SnapshotSeekKind
import java.io.File
import java.util.concurrent.TimeUnit

@RunWith(AndroidJUnit4::class)
class LocalPlaybackInstrumentationTest {
    @Test
    fun localFlacPlaysThroughCoreAndOboeAndMediaSession() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val app = context.applicationContext as ResonanceApplication
        val fixtureDir = File(context.cacheDir, "local-playback-${System.nanoTime()}").apply { mkdirs() }
        val fixture = File(fixtureDir, "tone.flac")
        instrumentation.context.assets.open("tone.flac").use { input ->
            fixture.outputStream().use { output -> input.copyTo(output) }
        }

        val meterLongs = LongArray(5)
        val meterFloats = FloatArray(2)
        // Core was loaded by Application.onCreate; touching the bridge verifies JNI + UniFFI coexistence.
        ResonanceAudioNative.readMeters(meterLongs, meterFloats)

        val first = LocalTrackInput(
            trackId = "fixture-1",
            title = "Fixture Tone",
            artist = "Resonance Test Fixture",
            album = "Test Asset",
            coverArtId = null,
            durationMs = 5_000UL,
            path = fixture.absolutePath,
            hintExt = "flac",
            replayGainLinear = 1.0f,
        )
        val second = first.copy(
            trackId = "fixture-2",
            title = "Fixture Tone II",
            album = "Test Asset II",
            coverArtId = "cover-2",
        )
        val third = first.copy(
            trackId = "fixture-3",
            title = "Fixture Tone III",
            album = "Test Asset III",
            coverArtId = null,
        )

        var controller: MediaController? = null
        var lastSnapshot: String? = null
        try {
            app.coreClient.loadLocalQueue(listOf(first, second), 0u)
            waitUntil("playing snapshot", diagnostic = { lastSnapshot ?: "null" }) {
                val snap = app.coreClient.playback.value
                lastSnapshot = "phase=${snap?.phase} buffering=${snap?.isBuffering} " +
                    "playing=${snap?.isPlaying} title=${snap?.title} artist=${snap?.artist} " +
                    "dur=${snap?.durationMs} err=${snap?.errorMessage} ver=${snap?.version}"
                snap != null &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.title == "Fixture Tone" &&
                    snap.artist == "Resonance Test Fixture"
            }
            val playingSnapshot = requireNotNull(app.coreClient.playback.value)
            assertEquals(5_000UL, playingSnapshot.durationMs)
            assertEquals(2, playingSnapshot.queue.size)
            assertEquals(0u, playingSnapshot.queueIndex)

            waitUntil("Oboe playback position to advance") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 150L
            }
            assertTrue("expected non-zero peak level", meterFloats[0] != 0f || meterFloats[1] != 0f)

            app.coreClient.commitSeek(2_500L)
            waitUntil("local seek jumps playhead", diagnostic = {
                val snap = app.coreClient.playback.value
                "pos=${meterLongs[1]} seek=${snap?.seekKind} phase=${snap?.phase} " +
                    "buffering=${snap?.isBuffering} err=${snap?.errorMessage}"
            }) {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                val snap = app.coreClient.playback.value
                meterLongs[1] >= 2_400L && meterLongs[1] < 4_000L &&
                    snap?.seekKind == SnapshotSeekKind.EXACT_LOCAL &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.errorMessage == null
            }
            waitUntil("local position advances after seek") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 2_700L
            }
            val beforePause = meterLongs[1]
            assertTrue("expected non-zero peak level", meterFloats[0] != 0f || meterFloats[1] != 0f)

            app.coreClient.pause()
            waitUntil("paused snapshot") {
                val snap = app.coreClient.playback.value
                snap != null && !snap.isPlaying && snap.phase == SnapshotPlaybackPhase.PAUSED
            }
            Thread.sleep(150)
            ResonanceAudioNative.readMeters(meterLongs, meterFloats)
            val pausedAt = meterLongs[1]
            Thread.sleep(300)
            ResonanceAudioNative.readMeters(meterLongs, meterFloats)
            assertTrue(
                "position must not advance while paused: $pausedAt -> ${meterLongs[1]}",
                meterLongs[1] - pausedAt <= 5L,
            )
            assertTrue(pausedAt >= beforePause)

            app.coreClient.play()
            waitUntil("resumed snapshot") {
                val snap = app.coreClient.playback.value
                snap != null && snap.isPlaying && snap.phase == SnapshotPlaybackPhase.PLAYING
            }
            waitUntil("resumed position to advance") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= pausedAt + 100L
            }

            val sessionToken = SessionToken(
                context,
                ComponentName(context, ResonanceMediaService::class.java),
            )
            controller = runBlocking {
                MediaController.Builder(context, sessionToken).buildAsync().get(5, TimeUnit.SECONDS)
            }
            waitUntil("media session metadata", diagnostic = {
                onMain {
                    val c = controller
                    val item = c?.currentMediaItem
                    val first = c?.getMediaItemAt(0)
                    "controller=${c != null} title=${c?.mediaMetadata?.title} " +
                        "artist=${c?.mediaMetadata?.artist} item=${item?.mediaId}:${item?.mediaMetadata?.title} " +
                        "first=${first?.mediaId}:${first?.mediaMetadata?.title} " +
                        "playlist=${c?.mediaItemCount} index=${c?.currentMediaItemIndex} " +
                        "state=${c?.playbackState} playWhenReady=${c?.playWhenReady}"
                }
            }) {
                onMain {
                    controller?.mediaMetadata?.title?.toString() == "Fixture Tone" &&
                        controller?.mediaMetadata?.artist?.toString() == "Resonance Test Fixture"
                }
            }
            assertEquals(5_000L, onMain { controller!!.duration })
            assertTrue(onMain { controller!!.playWhenReady })
            assertEquals("Fixture Tone", onMain { controller!!.mediaMetadata.title?.toString() })

            onMain { controller!!.pause() }
            waitUntil("system pause reaches core") {
                val snap = app.coreClient.playback.value
                snap != null && !snap.isPlaying && snap.phase == SnapshotPlaybackPhase.PAUSED
            }
            waitUntil("media session paused state") { onMain { !controller!!.playWhenReady } }

            onMain { controller!!.play() }
            waitUntil("system play reaches core") {
                val snap = app.coreClient.playback.value
                snap != null && snap.isPlaying && snap.phase == SnapshotPlaybackPhase.PLAYING
            }
            ResonanceAudioNative.readMeters(meterLongs, meterFloats)
            val beforeSystemResume = meterLongs[1]
            waitUntil("position advances after system play") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= beforeSystemResume + 50L
            }

            onMain { controller!!.seekToNextMediaItem() }
            waitUntil("next track metadata") {
                val snap = app.coreClient.playback.value
                snap != null && snap.title == "Fixture Tone II" && snap.queueIndex == 1u
            }
            waitUntil("media session next metadata") {
                onMain { controller?.mediaMetadata?.title?.toString() == "Fixture Tone II" }
            }
            onMain { controller!!.seekToPreviousMediaItem() }
            waitUntil("previous track metadata") {
                val snap = app.coreClient.playback.value
                snap != null && snap.title == "Fixture Tone" && snap.queueIndex == 0u
            }
            waitUntil("media session previous metadata") {
                onMain { controller?.mediaMetadata?.title?.toString() == "Fixture Tone" }
            }

            // Queue controls mutate core state through the real FFI snapshot lane.
            app.coreClient.loadLocalQueue(listOf(first, second, third), 0u)
            waitUntil("three-track queue snapshot") {
                val snap = app.coreClient.playback.value
                snap != null &&
                    snap.queue.map { it.id }.toList() == listOf("fixture-1", "fixture-2", "fixture-3") &&
                    snap.queueIndex == 0u
            }
            app.coreClient.cycleRepeat()
            waitUntil("repeat all") {
                app.coreClient.playback.value?.repeatMode == SnapshotRepeatMode.ALL
            }
            app.coreClient.cycleRepeat()
            waitUntil("repeat one") {
                app.coreClient.playback.value?.repeatMode == SnapshotRepeatMode.ONE
            }
            app.coreClient.cycleRepeat()
            waitUntil("repeat off") {
                app.coreClient.playback.value?.repeatMode == SnapshotRepeatMode.OFF
            }
            val seed = 0xDEADBEEFCAFEBABEuL
            app.coreClient.toggleShuffle(seed)
            waitUntil("shuffle enabled and deterministic order") {
                val snap = app.coreClient.playback.value
                snap != null &&
                    snap.shuffleEnabled &&
                    snap.currentTrackId == "fixture-1" &&
                    snap.queue.size == 3 &&
                    snap.queueIndex.toInt() ==
                    snap.queue.indexOfFirst { it.id == "fixture-1" }
            }
            app.coreClient.toggleShuffle(seed)
            waitUntil("unshuffle restores base order") {
                val snap = app.coreClient.playback.value
                snap != null &&
                    !snap.shuffleEnabled &&
                    snap.queue.map { it.id }.toList() ==
                    listOf("fixture-1", "fixture-2", "fixture-3") &&
                    snap.queueIndex == 0u
            }
            app.coreClient.moveQueueItem(2u, 0u)
            waitUntil("queue reorder keeps current track") {
                val snap = app.coreClient.playback.value
                snap != null &&
                    snap.queue.map { it.id }.toList() ==
                    listOf("fixture-3", "fixture-1", "fixture-2") &&
                    snap.currentTrackId == "fixture-1" &&
                    snap.queueIndex == 1u
            }
            app.coreClient.removeQueueIndex(0u)
            waitUntil("queue remove shifts active index") {
                val snap = app.coreClient.playback.value
                snap != null &&
                    snap.queue.map { it.id }.toList() ==
                    listOf("fixture-1", "fixture-2") &&
                    snap.currentTrackId == "fixture-1" &&
                    snap.queueIndex == 0u
            }

            // Two-track album boundary auto-advances gaplessly through the real engine.
            app.coreClient.playQueueIndex(0u)
            waitUntil("gapless first track playing") {
                val snap = app.coreClient.playback.value
                snap != null &&
                    snap.currentTrackId == "fixture-1" &&
                    snap.album == "Test Asset" &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING
            }
            val transitionStartMs = System.currentTimeMillis()
            waitUntil("gapless auto-advance to second track", timeoutMs = 12_000) {
                val snap = app.coreClient.playback.value
                snap != null &&
                    snap.currentTrackId == "fixture-2" &&
                    snap.queueIndex == 1u &&
                    snap.album == "Test Asset II" &&
                    snap.phase == SnapshotPlaybackPhase.PLAYING &&
                    snap.isPlaying
            }
            val transitionElapsedMs = System.currentTimeMillis() - transitionStartMs
            assertTrue(
                "gapless transition stalled: ${transitionElapsedMs}ms",
                transitionElapsedMs < 10_000L,
            )
            val secondStart = System.currentTimeMillis()
            waitUntil("second track position advances after gapless handoff") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[1] >= 100L
            }
            assertTrue(
                "second track did not start promptly",
                System.currentTimeMillis() - secondStart < 3_000L,
            )
            ResonanceAudioNative.readMeters(meterLongs, meterFloats)
            assertEquals("local playback must not underrun", 0L, meterLongs[4])
        } finally {
            if (controller != null) {
                runCatching { onMain { controller!!.release() } }
            }
            app.audioHost.shutdown()
            waitUntil("native handle detach on teardown") {
                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                meterLongs[0] == 0L && meterLongs[1] == 0L
            }
            assertNotNull(app.coreClient.playback.value)
            assertFalse(fixtureDir.deleteRecursively().not())
        }
    }

    private fun <T> onMain(block: () -> T): T {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val result = arrayOfNulls<Any?>(1)
        val error = arrayOfNulls<Throwable>(1)
        instrumentation.runOnMainSync {
            try {
                result[0] = block()
            } catch (t: Throwable) {
                error[0] = t
            }
        }
        error[0]?.let { throw it }
        @Suppress("UNCHECKED_CAST")
        return result[0] as T
    }

    private fun waitUntil(
        tag: String,
        timeoutMs: Long = 8_000,
        diagnostic: () -> String = { "" },
        condition: () -> Boolean,
    ) {
        val deadline = System.currentTimeMillis() + timeoutMs
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag (${diagnostic()})")
            }
            Thread.sleep(20)
        }
    }
}
