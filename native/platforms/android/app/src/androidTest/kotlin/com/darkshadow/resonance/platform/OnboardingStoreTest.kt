package com.darkshadow.resonance.platform

import android.content.Context
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class OnboardingStoreTest {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext

    @Test
    fun statePersistsResumesSkipsReplaysAndConsumesTourHook() {
        val prefsName = "onboarding-test-${System.nanoTime()}"
        try {
            val store = OnboardingStore(context, prefsName)
            val defaults = store.get()
            assertEquals(OnboardingStatus.PENDING, defaults.status)
            assertEquals(OnboardingStep.WELCOME, defaults.step)
            assertNull(defaults.path)
            assertEquals("", defaults.serverUrl)
            assertEquals("", defaults.username)
            assertFalse(defaults.tourPending)

            store.update {
                it.copy(
                    step = OnboardingStep.CONNECT,
                    path = OnboardingPath.SERVER,
                    serverUrl = "https://music.example.com",
                    username = "alice",
                )
            }
            val resumed = OnboardingStore(context, prefsName).get()
            assertEquals(OnboardingStatus.PENDING, resumed.status)
            assertEquals(OnboardingStep.CONNECT, resumed.step)
            assertEquals(OnboardingPath.SERVER, resumed.path)
            assertEquals("https://music.example.com", resumed.serverUrl)
            assertEquals("alice", resumed.username)
            assertFalse(resumed.tourPending)

            store.skip()
            assertEquals(OnboardingStatus.SKIPPED, OnboardingStore(context, prefsName).get().status)

            store.replay()
            val replayed = OnboardingStore(context, prefsName).get()
            assertEquals(OnboardingStatus.PENDING, replayed.status)
            assertEquals(OnboardingStep.WELCOME, replayed.step)
            assertNull(replayed.path)
            assertEquals("", replayed.serverUrl)
            assertEquals("", replayed.username)

            store.complete()
            val completed = OnboardingStore(context, prefsName)
            assertEquals(OnboardingStatus.COMPLETED, completed.get().status)
            assertTrue(completed.get().tourPending)
            assertTrue(completed.consumeTourPending())
            assertFalse(completed.consumeTourPending())
            assertFalse(OnboardingStore(context, prefsName).get().tourPending)
        } finally {
            context.getSharedPreferences(prefsName, Context.MODE_PRIVATE).edit().clear().commit()
        }
    }

    @Test
    fun malformedPersistedStateFallsBackToDefaults() {
        val prefsName = "onboarding-corrupt-${System.nanoTime()}"
        context.getSharedPreferences(prefsName, Context.MODE_PRIVATE)
            .edit()
            .putString(OnboardingStore.KEY_STATE, "{not-json")
            .commit()
        try {
            val state = OnboardingStore(context, prefsName).get()
            assertEquals(OnboardingStatus.PENDING, state.status)
            assertEquals(OnboardingStep.WELCOME, state.step)
            assertNull(state.path)
        } finally {
            context.getSharedPreferences(prefsName, Context.MODE_PRIVATE).edit().clear().commit()
        }
    }
}
