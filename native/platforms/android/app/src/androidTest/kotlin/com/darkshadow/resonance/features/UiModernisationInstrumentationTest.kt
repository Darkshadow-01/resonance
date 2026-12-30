package com.darkshadow.resonance.features

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.hasClickAction
import androidx.compose.ui.test.hasText
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.onRoot
import androidx.compose.ui.test.performClick
import androidx.compose.ui.unit.dp
import androidx.test.ext.junit.runners.AndroidJUnit4
import com.darkshadow.resonance.ui.theme.ResonanceDarkColors
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

@RunWith(AndroidJUnit4::class)
class UiModernisationInstrumentationTest {
    @get:Rule
    val composeRule = createComposeRule()

    @Test
    fun darkThemeTokensMeetContrastTargets() {
        val scheme = ResonanceDarkColors
        assertContrast("background", scheme.onBackground, scheme.background, 7.0)
        assertContrast("surface", scheme.onSurface, scheme.surface, 7.0)
        assertContrast("surfaceVariant", scheme.onSurfaceVariant, scheme.surfaceVariant, 4.5)
        assertContrast("primary", scheme.onPrimary, scheme.primary, 4.5)
        assertContrast("secondary", scheme.onSecondary, scheme.secondary, 4.5)
        assertContrast("errorContainer", scheme.onErrorContainer, scheme.errorContainer, 4.5)
    }

    @Test
    fun navigationExposesOnlyFinishedDestinationsAndTracksSelection() {
        assertEquals(
            listOf("Library", "Player", "EQ", "Settings"),
            MAIN_DESTINATIONS.map { it.label },
        )
        assertTrue(MAIN_DESTINATIONS.map { it.icon }.distinct().size == MAIN_DESTINATIONS.size)
        var selected by mutableStateOf(0)
        composeRule.setContent {
            MaterialTheme {
                MainNavigationBar(selectedIndex = selected, onSelect = { selected = it })
            }
        }
        composeRule.onNodeWithText("Library").assertIsDisplayed()
        composeRule.onNodeWithText("Player").assertIsDisplayed()
        composeRule.onNodeWithText("EQ").assertIsDisplayed()
        composeRule.onNodeWithText("Settings").assertIsDisplayed()
        composeRule.onNodeWithText("Devices").assertDoesNotExist()
        composeRule.onNodeWithContentDescription("Devices").assertDoesNotExist()
        composeRule.onNodeWithText("Player").performClick()
        composeRule.runOnIdle { assertEquals(1, selected) }
    }

    @Test
    fun navigationRailSupportsWideLayouts() {
        var selected by mutableStateOf(0)
        composeRule.setContent {
            MaterialTheme {
                MainNavigationRail(selectedIndex = selected, onSelect = { selected = it })
            }
        }
        composeRule.onNodeWithText("Library").assertIsDisplayed()
        composeRule.onNodeWithText("Settings").performClick()
        composeRule.runOnIdle { assertEquals(3, selected) }
    }

    @Test
    fun preferenceRowMeetsTouchTargetAndSwitchSemantics() {
        composeRule.setContent {
            MaterialTheme {
                TogglePreferenceRow(
                    title = "Sample switch",
                    description = "Helpful context",
                    checked = true,
                    onCheckedChange = {},
                )
            }
        }
        val node = composeRule.onNodeWithContentDescription("Sample switch").fetchSemanticsNode()
        val density = composeRule.onRoot().fetchSemanticsNode().layoutInfo.density
        val minHeightPx = with(density) { 48.dp.toPx() }
        assertTrue(
            "expected >= 48dp touch target, got ${node.boundsInRoot.height}px",
            node.boundsInRoot.height >= minHeightPx,
        )
        assertTrue(node.config.contains(SemanticsProperties.ToggleableState))
        composeRule.onNodeWithText("Helpful context").assertIsDisplayed()
        composeRule.onNode(hasText("Sample switch") and hasClickAction()).assertIsDisplayed()
    }

    @Test
    fun offlineBannerAnnouncesChangesPolitely() {
        composeRule.setContent {
            MaterialTheme { OfflineBanner(isOnline = false) }
        }
        val node = composeRule.onNodeWithContentDescription("Offline indicator").fetchSemanticsNode()
        assertEquals(
            LiveRegionMode.Polite,
            node.config.getOrNull(SemanticsProperties.LiveRegion),
        )
        composeRule.onNodeWithText("Offline — showing synced catalog and Downloads").assertIsDisplayed()
    }

    private fun assertContrast(label: String, foreground: Color, background: Color, minimum: Double) {
        val ratio = contrastRatio(foreground, background)
        assertTrue("$label contrast $ratio below $minimum", ratio >= minimum)
    }

    private fun contrastRatio(first: Color, second: Color): Double {
        val a = relativeLuminance(first)
        val b = relativeLuminance(second)
        return (maxOf(a, b) + 0.05) / (minOf(a, b) + 0.05)
    }

    private fun relativeLuminance(color: Color): Double {
        fun channel(value: Float): Double {
            val c = value.toDouble()
            return if (c <= 0.04045) c / 12.92 else Math.pow((c + 0.055) / 1.055, 2.4)
        }
        return 0.2126 * channel(color.red) +
            0.7152 * channel(color.green) +
            0.0722 * channel(color.blue)
    }
}
