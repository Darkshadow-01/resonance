package com.darkshadow.resonance.ui.icons

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.path
import androidx.compose.ui.unit.dp

/** Small Material-compatible icon set kept local to avoid shipping the full extended icon pack. */
object ResonanceIcons {
    val Equalizer: ImageVector by lazy {
        icon("Equalizer") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(4f, 20f); horizontalLineTo(8f); verticalLineTo(10f); horizontalLineTo(4f); close()
                moveTo(10f, 20f); horizontalLineTo(14f); verticalLineTo(4f); horizontalLineTo(10f); close()
                moveTo(16f, 20f); horizontalLineTo(20f); verticalLineTo(13f); horizontalLineTo(16f); close()
            }
        }
    }
    val Pause: ImageVector by lazy {
        icon("Pause") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(6f, 19f); horizontalLineTo(10f); verticalLineTo(5f); horizontalLineTo(6f); close()
                moveTo(14f, 5f); verticalLineTo(19f); horizontalLineTo(18f); verticalLineTo(5f); close()
            }
        }
    }
    val SkipNext: ImageVector by lazy {
        icon("SkipNext") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(6f, 18f); lineTo(14.5f, 12f); lineTo(6f, 6f); close()
                moveTo(16f, 6f); horizontalLineTo(18f); verticalLineTo(18f); horizontalLineTo(16f); close()
            }
        }
    }
    val SkipPrevious: ImageVector by lazy {
        icon("SkipPrevious") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(6f, 6f); horizontalLineTo(8f); verticalLineTo(18f); horizontalLineTo(6f); close()
                moveTo(9.5f, 12f); lineTo(18f, 18f); verticalLineTo(6f); close()
            }
        }
    }
    val Shuffle: ImageVector by lazy {
        icon("Shuffle") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(10.59f, 9.17f); lineTo(5.41f, 4f); lineTo(4f, 5.41f); lineTo(9.17f, 10.58f); close()
                moveTo(14.5f, 4f); lineTo(16.54f, 6.04f); lineTo(4f, 18.59f); lineTo(5.41f, 20f)
                lineTo(17.96f, 7.46f); lineTo(20f, 9.5f); verticalLineTo(4f); close()
                moveTo(14.83f, 13.41f); lineTo(13.42f, 14.82f); lineTo(16.55f, 17.95f)
                lineTo(14.5f, 20f); horizontalLineTo(20f); verticalLineTo(14.5f)
                lineTo(17.96f, 16.54f); close()
            }
        }
    }
    val Repeat: ImageVector by lazy {
        icon("Repeat") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(7f, 7f); horizontalLineTo(17f); verticalLineTo(10f); lineTo(21f, 6f); lineTo(17f, 2f)
                verticalLineTo(5f); horizontalLineTo(5f); verticalLineTo(11f); horizontalLineTo(7f); close()
                moveTo(17f, 17f); horizontalLineTo(7f); verticalLineTo(14f); lineTo(3f, 18f); lineTo(7f, 22f)
                verticalLineTo(19f); horizontalLineTo(19f); verticalLineTo(13f); horizontalLineTo(17f); close()
            }
        }
    }
    val CloudOff: ImageVector by lazy {
        icon("CloudOff") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(19.35f, 10.04f); curveTo(18.67f, 6.59f, 15.64f, 4f, 12f, 4f)
                curveTo(10.52f, 4f, 9.15f, 4.43f, 7.99f, 5.17f)
                lineTo(9.45f, 6.63f); curveTo(10.21f, 6.23f, 11.08f, 6f, 12f, 6f)
                curveTo(15.04f, 6f, 17.5f, 8.46f, 17.5f, 11.5f); verticalLineTo(12f)
                horizontalLineTo(19f); curveTo(20.66f, 12f, 22f, 13.34f, 22f, 15f)
                curveTo(22f, 16.13f, 21.36f, 17.11f, 20.44f, 17.62f)
                lineTo(21.89f, 19.07f); curveTo(23.16f, 18.16f, 24f, 16.68f, 24f, 15f)
                curveTo(24f, 12.36f, 21.95f, 10.22f, 19.35f, 10.04f); close()
                moveTo(3f, 5.27f); lineTo(5.75f, 8.01f); curveTo(2.56f, 8.15f, 0f, 10.77f, 0f, 14f)
                curveTo(0f, 17.31f, 2.69f, 20f, 6f, 20f); horizontalLineTo(17.73f)
                lineTo(19.73f, 22f); lineTo(21f, 20.73f); lineTo(4.27f, 4f); close()
                moveTo(7.73f, 10f); lineTo(15.73f, 18f); horizontalLineTo(6f)
                curveTo(3.79f, 18f, 2f, 16.21f, 2f, 14f)
                curveTo(2f, 11.79f, 3.79f, 10f, 6f, 10f); close()
            }
        }
    }
    val StarBorder: ImageVector by lazy {
        icon("StarBorder") {
            path(fill = SolidColor(Color.Black)) {
                moveTo(22f, 9.24f); lineTo(14.81f, 8.62f); lineTo(12f, 2f); lineTo(9.19f, 8.63f)
                lineTo(2f, 9.24f); lineTo(7.46f, 13.97f); lineTo(5.82f, 21f); lineTo(12f, 17.27f)
                lineTo(18.18f, 21f); lineTo(16.55f, 13.97f); close()
                moveTo(12f, 15.4f); lineTo(8.24f, 17.67f); lineTo(9.24f, 13.39f)
                lineTo(5.92f, 10.51f); lineTo(10.3f, 10.13f); lineTo(12f, 6.1f)
                lineTo(13.71f, 10.14f); lineTo(18.09f, 10.52f); lineTo(14.77f, 13.4f)
                lineTo(15.77f, 17.68f); close()
            }
        }
    }

    private fun icon(name: String, block: ImageVector.Builder.() -> ImageVector.Builder): ImageVector =
        ImageVector.Builder(
            name = name,
            defaultWidth = 24.dp,
            defaultHeight = 24.dp,
            viewportWidth = 24f,
            viewportHeight = 24f,
        ).block().build()
}
