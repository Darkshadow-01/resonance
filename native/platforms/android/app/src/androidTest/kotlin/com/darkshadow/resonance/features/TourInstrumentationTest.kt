package com.darkshadow.resonance.features

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithText
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import com.darkshadow.resonance.platform.TOUR_STEPS
import com.darkshadow.resonance.platform.TourStatus
import com.darkshadow.resonance.platform.TourStore
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class TourInstrumentationTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun advancesOnSuggestedActionAndContinueThenCompletes() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val prefsName = "tour-ui-advance-${System.nanoTime()}"
        val store = TourStore(context, prefsName)
        try {
            store.replay()
            setTourContent(store)

            waitForText("Your library, indexed locally")
            composeRule.onNodeWithText("Step 1 of 5").assertExists()
            composeRule.onNodeWithContentDescription("Guided tour spotlight").assertExists()
            composeRule.onNodeWithText(
                "Tap Library in the bottom bar to open your collection.",
            ).assertExists()

            // Performing the suggested action advances the tour.
            composeRule.onNodeWithContentDescription("target nav-library").performClick()
            waitForText("Move around quickly")
            assertEquals(1, store.get().stepIndex)
            assertEquals(1, TourStore(context, prefsName).get().stepIndex)

            // Explicit Continue also advances.
            composeRule.onNodeWithText("Continue").performClick()
            waitForText("The player stays with you")
            assertEquals(2, store.get().stepIndex)

            composeRule.onNodeWithContentDescription("target player-play").performClick()
            waitForText("Know what's playing next")
            assertEquals(3, store.get().stepIndex)

            composeRule.onNodeWithText("Continue").performClick()
            waitForText("Make Resonance yours")
            assertEquals(4, store.get().stepIndex)

            composeRule.onNodeWithText("Finish").performClick()
            waitFor("completed persisted") {
                store.get().status == TourStatus.COMPLETED &&
                    TourStore(context, prefsName).get().status == TourStatus.COMPLETED
            }
            composeRule.onNodeWithText("Make Resonance yours").assertDoesNotExist()
            composeRule.onNodeWithContentDescription("Guided tour spotlight").assertDoesNotExist()
        } finally {
            clearPrefs(context, prefsName)
        }
    }

    @Test
    fun pauseResumeSkipAndReplayRestorePersistedStep() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val prefsName = "tour-ui-controls-${System.nanoTime()}"
        val store = TourStore(context, prefsName)
        try {
            store.replay()
            store.advance()
            setTourContent(store)
            waitForText("Move around quickly")

            composeRule.onNodeWithText("Pause").performClick()
            waitForText("Guided tour paused")
            composeRule.onNodeWithText("Paused at step 2 of 5").assertExists()
            assertEquals(TourStatus.PAUSED, store.get().status)

            // Suggested actions do not advance while paused.
            composeRule.onNodeWithContentDescription("target nav-player").performClick()
            assertEquals(1, store.get().stepIndex)
            assertEquals(TourStatus.PAUSED, TourStore(context, prefsName).get().status)

            composeRule.onNodeWithText("Resume tour").performClick()
            waitForText("Move around quickly")
            assertEquals(TourStatus.ACTIVE, store.get().status)
            assertEquals(1, store.get().stepIndex)

            composeRule.onNodeWithText("Skip tour").performClick()
            waitFor("skipped persisted") {
                store.get().status == TourStatus.SKIPPED &&
                    TourStore(context, prefsName).get().status == TourStatus.SKIPPED &&
                    TourStore(context, prefsName).get().stepIndex == 1
            }
            composeRule.onNodeWithText("Move around quickly").assertDoesNotExist()
            composeRule.onNodeWithContentDescription("Guided tour spotlight").assertDoesNotExist()

            // Replay restarts from step 1 and shows the coachmark again.
            store.replay()
            waitForText("Your library, indexed locally")
            assertEquals(TourStatus.ACTIVE, store.get().status)
            assertEquals(0, store.get().stepIndex)
        } finally {
            clearPrefs(context, prefsName)
        }
    }

    private fun setTourContent(store: TourStore) {
        composeRule.setContent {
            val state by store.state.collectAsState()
            val targets = remember { TourTargets() }
            MaterialTheme {
                CompositionLocalProvider(LocalTourTargets provides targets) {
                    Box(modifier = Modifier.fillMaxSize()) {
                        Column(modifier = Modifier.padding(16.dp)) {
                            TOUR_STEPS.forEach { step ->
                                OutlinedButton(
                                    onClick = {
                                        val current = store.get()
                                        val activeStep = TOUR_STEPS.getOrNull(current.stepIndex)
                                        if (current.status == TourStatus.ACTIVE &&
                                            activeStep?.targetKey == step.targetKey
                                        ) {
                                            store.advance()
                                        }
                                    },
                                    modifier = Modifier
                                        .tourTarget(step.targetKey)
                                        .semantics { contentDescription = "target ${step.targetKey}" },
                                ) {
                                    Text("Target ${step.targetKey}")
                                }
                            }
                        }
                        GuidedTourOverlay(
                            state = state,
                            targets = targets,
                            onAdvance = { store.advance() },
                            onPause = { store.pause() },
                            onResume = { store.resume() },
                            onSkip = { store.skip() },
                        )
                    }
                }
            }
        }
    }

    private fun hasText(text: String): Boolean =
        composeRule.onAllNodesWithText(text).fetchSemanticsNodes().isNotEmpty()

    private fun waitForText(text: String) {
        waitFor(text) { hasText(text) }
    }

    private fun waitFor(tag: String, condition: () -> Boolean) {
        val deadline = System.currentTimeMillis() + 5_000
        while (!condition()) {
            if (System.currentTimeMillis() >= deadline) {
                throw AssertionError("timed out waiting for $tag")
            }
            Thread.sleep(25)
        }
    }

    private fun clearPrefs(context: android.content.Context, prefsName: String) {
        context.getSharedPreferences(prefsName, android.content.Context.MODE_PRIVATE)
            .edit().clear().commit()
    }
}
