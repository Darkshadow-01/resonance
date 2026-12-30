package com.darkshadow.resonance.platform

import android.content.Context
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TourStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun statePersistsAdvancesPausesResumesSkipsAndReplays() {
        val prefsName = "tour-test-${System.nanoTime()}"
        try {
            val store = TourStore(context, prefsName)
            assertEquals(TourStatus.IDLE, store.get().status)
            assertEquals(0, store.get().stepIndex)
            assertEquals(5, TOUR_STEPS.size)

            store.replay()
            val replayed = TourStore(context, prefsName).get()
            assertEquals(TourStatus.ACTIVE, replayed.status)
            assertEquals(0, replayed.stepIndex)

            store.advance()
            assertEquals(1, store.get().stepIndex)
            store.pause()
            assertEquals(TourStatus.PAUSED, store.get().status)
            val paused = TourStore(context, prefsName).get()
            assertEquals(TourStatus.PAUSED, paused.status)
            assertEquals(1, paused.stepIndex)

            // Paused tour does not advance on actions.
            store.advance()
            assertEquals(1, store.get().stepIndex)

            store.resume()
            assertEquals(TourStatus.ACTIVE, store.get().status)
            assertEquals(1, store.get().stepIndex)

            store.advance()
            store.skip()
            assertEquals(TourStatus.SKIPPED, store.get().status)
            assertEquals(2, store.get().stepIndex)
            val skipped = TourStore(context, prefsName).get()
            assertEquals(TourStatus.SKIPPED, skipped.status)
            assertEquals(2, skipped.stepIndex)

            // Resume after skip continues from the saved step.
            store.resume()
            assertEquals(TourStatus.ACTIVE, store.get().status)
            assertEquals(2, store.get().stepIndex)

            store.advance()
            store.advance()
            assertEquals(4, store.get().stepIndex)
            store.advance()
            assertEquals(TourStatus.COMPLETED, store.get().status)
            assertEquals(TourStatus.COMPLETED, TourStore(context, prefsName).get().status)

            // Completed tour does not advance further; replay restarts at step 1.
            store.advance()
            assertEquals(TourStatus.COMPLETED, store.get().status)
            store.replay()
            assertEquals(TourStatus.ACTIVE, store.get().status)
            assertEquals(0, store.get().stepIndex)
            assertEquals(TourStatus.ACTIVE, TourStore(context, prefsName).get().status)
        } finally {
            context.getSharedPreferences(prefsName, Context.MODE_PRIVATE).edit().clear().commit()
        }
    }

    @Test
    fun malformedOrOutOfRangePersistedStateFallsBackSafely() {
        val malformedName = "tour-corrupt-${System.nanoTime()}"
        val rangeName = "tour-range-${System.nanoTime()}"
        context.getSharedPreferences(malformedName, Context.MODE_PRIVATE)
            .edit()
            .putString(TourStore.KEY_STATE, "{not-json")
            .commit()
        context.getSharedPreferences(rangeName, Context.MODE_PRIVATE)
            .edit()
            .putString(TourStore.KEY_STATE, """{"status":"active","stepIndex":99}""")
            .commit()
        try {
            val malformed = TourStore(context, malformedName).get()
            assertEquals(TourStatus.IDLE, malformed.status)
            assertEquals(0, malformed.stepIndex)

            val outOfRange = TourStore(context, rangeName).get()
            assertEquals(TourStatus.ACTIVE, outOfRange.status)
            assertEquals(0, outOfRange.stepIndex)
            assertTrue(TOUR_STEPS[outOfRange.stepIndex].targetKey.isNotBlank())
        } finally {
            context.getSharedPreferences(malformedName, Context.MODE_PRIVATE)
                .edit().clear().commit()
            context.getSharedPreferences(rangeName, Context.MODE_PRIVATE)
                .edit().clear().commit()
        }
    }
}
