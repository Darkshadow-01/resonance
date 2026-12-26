package com.darkshadow.resonance.features

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient

@Composable
fun PlayerFeatureScreen(core: CoreClient) {
    val playbackState by core.playback.collectAsState()
    val meters by core.meters.collectAsState()
    var draggingMs by remember { mutableStateOf<Float?>(null) }

    val playback = playbackState
    if (playback == null) {
        Text("Initializing core…", style = MaterialTheme.typography.bodyMedium)
        return
    }
    val duration = playback.durationMs.toLong().coerceAtLeast(1L).toFloat()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        Text(
            text = playback.title ?: "Ready",
            style = MaterialTheme.typography.titleLarge,
        )
        Text(
            text = playback.artist ?: "Connect a server or play offline tracks",
            style = MaterialTheme.typography.bodyMedium,
        )
        playback.signalSummary?.let { summary ->
            Text(text = summary, style = MaterialTheme.typography.labelSmall)
        }

        // Debounced scrub: animates smoothly locally, commits only on finger release.
        Slider(
            value = draggingMs ?: meters.positionMs.toFloat(),
            onValueChange = { draggingMs = it },
            onValueChangeFinished = {
                draggingMs?.let { core.commitSeek(it.toLong()) }
                draggingMs = null
            },
            valueRange = 0f..duration,
            modifier = Modifier.fillMaxWidth(),
        )

        Row(horizontalArrangement = Arrangement.spacedBy(24.dp)) {
            Button(onClick = { if (playback.isPlaying) core.pause() else core.play() }) {
                Text(if (playback.isPlaying) "Pause" else "Play")
            }
        }
    }
}
