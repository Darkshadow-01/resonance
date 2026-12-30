package com.darkshadow.resonance.features

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.RoundRect
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.platform.TOUR_STEPS
import com.darkshadow.resonance.platform.TourState
import com.darkshadow.resonance.platform.TourStatus

@Stable
class TourTargets {
    internal val bounds = mutableStateMapOf<String, Rect>()

    fun update(key: String, rect: Rect) {
        bounds[key] = rect
    }

    fun remove(key: String) {
        bounds.remove(key)
    }

    fun clear() = bounds.clear()
}

val LocalTourTargets = compositionLocalOf<TourTargets?> { null }

/**
 * Records this control's bounds so the tour spotlight can highlight the real control.
 */
@Composable
fun Modifier.tourTarget(key: String): Modifier {
    val targets = LocalTourTargets.current ?: return this
    DisposableEffect(targets, key) {
        onDispose { targets.remove(key) }
    }
    return onGloballyPositioned { coords ->
        if (coords.isAttached) targets.update(key, coords.boundsInRoot())
    }
}

@Composable
fun GuidedTourOverlay(
    state: TourState,
    targets: TourTargets,
    onAdvance: () -> Unit,
    onPause: () -> Unit,
    onResume: () -> Unit,
    onSkip: () -> Unit,
) {
    if (state.status != TourStatus.ACTIVE && state.status != TourStatus.PAUSED) return
    val step = TOUR_STEPS.getOrNull(state.stepIndex) ?: return
    val targetRect = targets.bounds[step.targetKey]
    val total = TOUR_STEPS.size
    val accent = MaterialTheme.colorScheme.primary

    BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
        val density = LocalDensity.current
        val expandPx = with(density) { 6.dp.toPx() }
        val cornerPx = with(density) { 12.dp.toPx() }
        val strokePx = with(density) { 2.dp.toPx() }
        val hole = targetRect?.let { it.inflate(expandPx) }

        Canvas(
            modifier = Modifier
                .fillMaxSize()
                .semantics { contentDescription = "Guided tour spotlight" },
        ) {
            val path = Path().apply {
                fillType = PathFillType.EvenOdd
                addRect(Rect(0f, 0f, size.width, size.height))
                if (hole != null) {
                    addRoundRect(RoundRect(rect = hole, cornerRadius = CornerRadius(cornerPx)))
                }
            }
            drawPath(path, Color.Black.copy(alpha = 0.55f))
            if (hole != null) {
                drawRoundRect(
                    color = accent,
                    topLeft = hole.topLeft,
                    size = hole.size,
                    cornerRadius = CornerRadius(cornerPx),
                    style = Stroke(width = strokePx),
                )
            }
        }

        val cardAtTop = targetRect != null && targetRect.center.y > constraints.maxHeight / 2f
        Surface(
            modifier = Modifier
                .align(if (cardAtTop) Alignment.TopCenter else Alignment.BottomCenter)
                .padding(
                    start = 16.dp,
                    end = 16.dp,
                    top = if (cardAtTop) 72.dp else 16.dp,
                    bottom = if (cardAtTop) 16.dp else 112.dp,
                )
                .fillMaxWidth()
                .pointerInput(Unit) { detectTapGestures { } },
            shape = RoundedCornerShape(20.dp),
            tonalElevation = 6.dp,
            shadowElevation = 12.dp,
        ) {
            if (state.status == TourStatus.ACTIVE) {
                Column(
                    modifier = Modifier.padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = step.area,
                            style = MaterialTheme.typography.labelMedium,
                            color = MaterialTheme.colorScheme.primary,
                        )
                        Text(
                            text = "Step ${state.stepIndex + 1} of $total",
                            style = MaterialTheme.typography.labelSmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    Text(text = step.title, style = MaterialTheme.typography.titleLarge)
                    Text(
                        text = step.body,
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                    Surface(
                        color = MaterialTheme.colorScheme.primaryContainer,
                        shape = RoundedCornerShape(10.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text(
                            text = step.prompt,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onPrimaryContainer,
                            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TextButton(onClick = onSkip) { Text("Skip tour") }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = onPause) { Text("Pause") }
                            Button(onClick = onAdvance) {
                                Text(if (state.stepIndex == TOUR_STEPS.lastIndex) "Finish" else "Continue")
                            }
                        }
                    }
                }
            } else {
                Column(
                    modifier = Modifier.padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = "Guided tour paused",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.primary,
                    )
                    Text(
                        text = "Paused at step ${state.stepIndex + 1} of $total",
                        style = MaterialTheme.typography.titleLarge,
                    )
                    Text(
                        text = "${step.area}: ${step.title}",
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                        textAlign = TextAlign.Start,
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        TextButton(onClick = onSkip) { Text("Skip tour") }
                        Button(onClick = onResume) { Text("Resume tour") }
                    }
                }
            }
        }
    }
}
