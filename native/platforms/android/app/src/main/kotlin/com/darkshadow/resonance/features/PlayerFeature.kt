package com.darkshadow.resonance.features

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotRepeatMode
import uniffi.resonance.SnapshotSeekKind

internal fun formatPlaybackTime(ms: Long): String {
    val totalSeconds = (ms.coerceAtLeast(0L)) / 1_000L
    val minutes = totalSeconds / 60L
    val seconds = totalSeconds % 60L
    return "$minutes:${seconds.toString().padStart(2, '0')}"
}

internal fun seekLimitMessage(seekKind: SnapshotSeekKind, maxSeekableMs: Long): String? =
    if (seekKind != SnapshotSeekKind.BUFFERED_ONLY) {
        null
    } else if (maxSeekableMs > 0L) {
        "Seek limited to buffered audio · up to ${formatPlaybackTime(maxSeekableMs)}"
    } else {
        "Seek limited to buffered audio until more of this stream arrives"
    }

internal fun phaseLabel(phase: SnapshotPlaybackPhase): String = when (phase) {
    SnapshotPlaybackPhase.IDLE -> "Idle"
    SnapshotPlaybackPhase.BUFFERING -> "Buffering"
    SnapshotPlaybackPhase.PLAYING -> "Playing"
    SnapshotPlaybackPhase.PAUSED -> "Paused"
    SnapshotPlaybackPhase.ENDED -> "Ended"
}

internal fun repeatLabel(mode: SnapshotRepeatMode): String = when (mode) {
    SnapshotRepeatMode.OFF -> "Off"
    SnapshotRepeatMode.ALL -> "All"
    SnapshotRepeatMode.ONE -> "One"
}

@Composable
fun PlayerFeatureScreen(core: CoreClient) {
    val playbackState by core.playback.collectAsState()
    val meters by core.meters.collectAsState()
    val scope = rememberCoroutineScope()
    var draggingMs by remember { mutableStateOf<Float?>(null) }

    val playback = playbackState
    if (playback == null) {
        Text("Initializing core…", style = MaterialTheme.typography.bodyMedium)
        return
    }
    val hasTrack = playback.currentTrackId != null
    val durationMs = playback.durationMs.toLong().coerceAtLeast(1L)
    val bufferedLimitMs = playback.maxSeekableMs.toLong()
    val seekableMaxMs = if (
        playback.seekKind == SnapshotSeekKind.BUFFERED_ONLY && bufferedLimitMs > 0L
    ) {
        bufferedLimitMs.coerceIn(1L, durationMs)
    } else {
        durationMs
    }
    val positionMs = (draggingMs?.toLong() ?: meters.positionMs).coerceIn(0L, seekableMaxMs)

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(20.dp),
    ) {
        Text(
            text = playback.title ?: "Nothing playing",
            style = MaterialTheme.typography.titleLarge,
        )
        Text(
            text = playback.artist ?: if (hasTrack) "Unknown artist" else "Play a local track to start",
            style = MaterialTheme.typography.bodyMedium,
        )
        playback.album?.let { album ->
            if (album.isNotBlank()) {
                Text(text = album, style = MaterialTheme.typography.bodySmall)
            }
        }
        Text(
            text = "${formatPlaybackTime(positionMs)} / ${formatPlaybackTime(durationMs)} · ${phaseLabel(playback.phase)}",
            style = MaterialTheme.typography.labelLarge,
        )
        playback.sourceSummary?.let { source ->
            Text(text = source, style = MaterialTheme.typography.labelMedium)
        }
        playback.signalSummary?.let { summary ->
            Text(text = summary, style = MaterialTheme.typography.labelSmall)
        }
        playback.errorMessage?.let { error ->
            Text(
                text = error,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.error,
            )
            if (playback.phase == SnapshotPlaybackPhase.ENDED) {
                Button(onClick = {
                    scope.launch {
                        runCatching { withContext(Dispatchers.IO) { core.retryPlayback() } }
                    }
                }) {
                    Text("Retry")
                }
            }
        }

        // Debounced scrub: animates smoothly locally, commits only on finger release.
        Slider(
            value = positionMs.toFloat(),
            onValueChange = { if (hasTrack) draggingMs = it },
            onValueChangeFinished = {
                draggingMs?.let { core.commitSeek(it.toLong()) }
                draggingMs = null
            },
            enabled = hasTrack,
            valueRange = 0f..seekableMaxMs.toFloat().coerceAtLeast(1f),
            modifier = Modifier.fillMaxWidth(),
        )
        seekLimitMessage(playback.seekKind, bufferedLimitMs)?.let { limitMessage ->
            Text(
                text = limitMessage,
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Button(onClick = { core.previousTrack() }, enabled = hasTrack) {
                Text("Previous")
            }
            Button(
                onClick = { if (playback.isPlaying) core.pause() else core.play() },
                enabled = hasTrack,
            ) {
                Text(if (playback.isPlaying) "Pause" else "Play")
            }
            Button(onClick = { core.nextTrack() }, enabled = hasTrack) {
                Text("Next")
            }
        }

        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Button(
                onClick = { core.toggleShuffle((System.nanoTime().toULong() or 1uL)) },
                enabled = playback.queue.size > 1,
            ) {
                Text(if (playback.shuffleEnabled) "Shuffle On" else "Shuffle Off")
            }
            Button(onClick = { core.cycleRepeat() }, enabled = hasTrack) {
                Text("Repeat: ${repeatLabel(playback.repeatMode)}")
            }
        }

        Text("Queue (${playback.queue.size})", style = MaterialTheme.typography.titleMedium)
        LazyColumn(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            itemsIndexed(playback.queue) { index, item ->
                val isCurrent = index == playback.queueIndex.toInt()
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(
                            text = if (isCurrent) "▶ ${item.title}" else item.title,
                            style = MaterialTheme.typography.bodyMedium,
                        )
                        Text(
                            text = "${item.artist} · ${item.album}",
                            style = MaterialTheme.typography.labelSmall,
                        )
                    }
                    Button(
                        onClick = { core.moveQueueItem(index.toUInt(), (index - 1).toUInt()) },
                        enabled = index > 0,
                    ) {
                        Text("Up")
                    }
                    Button(onClick = { core.removeQueueIndex(index.toUInt()) }) {
                        Text("Remove")
                    }
                }
            }
        }
    }
}
