package com.darkshadow.resonance.features

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

@Composable
fun MiniPlayerBar(core: CoreClient) {
    val playback by core.playback.collectAsState()
    val meters by core.meters.collectAsState()
    val snap = playback ?: return
    if (snap.currentTrackId == null) return
    val scope = rememberCoroutineScope()
    fun runCore(block: () -> Unit) {
        scope.launch { runCatching { withContext(Dispatchers.IO) { block() } } }
    }

    val durationMs = snap.durationMs.toLong().coerceAtLeast(1L)
    val positionMs = meters.positionMs.coerceIn(0L, durationMs)

    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 12.dp, vertical = 6.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = snap.title ?: "Nothing playing",
                    style = MaterialTheme.typography.bodyMedium,
                    maxLines = 1,
                )
                Text(
                    text = "${snap.artist ?: "Unknown artist"} · ${formatPlaybackTime(positionMs)} / ${formatPlaybackTime(durationMs)} · ${phaseLabel(snap.phase)}",
                    style = MaterialTheme.typography.labelSmall,
                    maxLines = 1,
                )
            }
            TextButton(onClick = { runCore { core.previousTrack() } }) { Text("Prev") }
            TextButton(onClick = { runCore { if (snap.isPlaying) core.pause() else core.play() } }) {
                Text(if (snap.isPlaying) "Pause" else "Play")
            }
            TextButton(onClick = { runCore { core.nextTrack() } }) { Text("Next") }
        }
    }
}
