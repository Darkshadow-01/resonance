package com.darkshadow.resonance.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/** Warm charcoal and amber tokens shared with the Resonance desktop identity. */
val ResonanceDarkColors = darkColorScheme(
    primary = Color(0xFFE8A43A),
    onPrimary = Color(0xFF141210),
    primaryContainer = Color(0xFF4A3720),
    onPrimaryContainer = Color(0xFFF0B86A),
    inversePrimary = Color(0xFF7A5200),
    secondary = Color(0xFF5B9A8B),
    onSecondary = Color(0xFF0D1714),
    secondaryContainer = Color(0xFF243B35),
    onSecondaryContainer = Color(0xFFCDEBE2),
    tertiary = Color(0xFFE8907A),
    onTertiary = Color(0xFF2D130D),
    tertiaryContainer = Color(0xFF4B251D),
    onTertiaryContainer = Color(0xFFFFDAD2),
    background = Color(0xFF141210),
    onBackground = Color(0xFFF0EDE8),
    surface = Color(0xFF1C1A17),
    onSurface = Color(0xFFF0EDE8),
    surfaceVariant = Color(0xFF2E2A26),
    onSurfaceVariant = Color(0xFFC7C0B8),
    surfaceTint = Color(0xFFE8A43A),
    inverseSurface = Color(0xFFF0EDE8),
    inverseOnSurface = Color(0xFF1C1A17),
    error = Color(0xFFF87171),
    onError = Color(0xFF2B0C0C),
    errorContainer = Color(0xFF5C1D1D),
    onErrorContainer = Color(0xFFFFDAD6),
    outline = Color(0xFF9C948B),
    outlineVariant = Color(0xFF4C4640),
    scrim = Color(0xFF000000),
    surfaceBright = Color(0xFF373229),
    surfaceDim = Color(0xFF141210),
    surfaceContainerLowest = Color(0xFF100E0D),
    surfaceContainerLow = Color(0xFF1C1A17),
    surfaceContainer = Color(0xFF252220),
    surfaceContainerHigh = Color(0xFF2E2A26),
    surfaceContainerHighest = Color(0xFF373229),
)

@Composable
fun ResonanceTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = ResonanceDarkColors, content = content)
}
