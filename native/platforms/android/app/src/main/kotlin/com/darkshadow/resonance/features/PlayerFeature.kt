package com.darkshadow.resonance.features

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.ui.icons.ResonanceIcons
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.resonance.SnapshotPlaybackPhase
import uniffi.resonance.SnapshotReplayGainMode
import uniffi.resonance.SnapshotRepeatMode
import uniffi.resonance.SnapshotSeekKind
import uniffi.resonance.StreamQuality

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

internal fun replayGainModeLabel(mode: SnapshotReplayGainMode): String = when (mode) {
    SnapshotReplayGainMode.OFF -> "Off"
    SnapshotReplayGainMode.TRACK -> "Track"
    SnapshotReplayGainMode.ALBUM -> "Album"
}

internal fun streamQualityLabel(quality: StreamQuality): String = when (quality) {
    StreamQuality.Original -> "Original"
    is StreamQuality.Mp3Transcode -> "MP3 ${quality.maxBitrateKbps} kbps"
}

@Composable
fun PlayerFeatureScreen(
    core: CoreClient,
    isOnline: Boolean = true,
    onTourAction: (String) -> Unit = {},
) {
    val playbackState by core.playback.collectAsState()
    val meters by core.meters.collectAsState()
    val library by core.library.collectAsState()
    val downloadedIds = library?.downloads.orEmpty()
        .filter { it.state == uniffi.resonance.SnapshotDownloadState.COMPLETE }
        .map { it.trackId }
        .toSet()
    val scope = rememberCoroutineScope()
    fun runCore(block: () -> Unit) {
        scope.launch { runCatching { withContext(Dispatchers.IO) { block() } } }
    }
    var draggingMs by remember { mutableStateOf<Float?>(null) }

    val playback = playbackState
    if (playback == null) {
        Text(
            "Initializing core…",
            style = MaterialTheme.typography.bodyMedium,
            modifier = Modifier.padding(20.dp),
        )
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

    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            modifier = Modifier
                .widthIn(max = 760.dp)
                .fillMaxWidth()
                .fillMaxHeight()
                .padding(horizontal = 20.dp, vertical = 16.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                text = playback.title ?: "Nothing playing",
                style = MaterialTheme.typography.titleLarge,
                modifier = Modifier.semantics { heading() },
            )
            Text(
                text = playback.artist ?: if (hasTrack) "Unknown artist" else "Play a local track to start",
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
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
                Text(
                    text = summary,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (library?.cleartextHttp == true) {
                Text(
                    text = "Cleartext HTTP active for this local server",
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.error,
                )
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
                    draggingMs?.let { target -> runCore { core.commitSeek(target.toLong()) } }
                    draggingMs = null
                },
                enabled = hasTrack,
                valueRange = 0f..seekableMaxMs.toFloat().coerceAtLeast(1f),
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { contentDescription = "Playback position" },
            )
            seekLimitMessage(playback.seekKind, bufferedLimitMs)?.let { limitMessage ->
                Text(
                    text = limitMessage,
                    style = MaterialTheme.typography.labelSmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                IconButton(
                    onClick = { runCore { core.previousTrack() } },
                    enabled = hasTrack,
                ) {
                    Icon(
                        imageVector = ResonanceIcons.SkipPrevious,
                        contentDescription = "Previous track",
                    )
                }
                Button(
                    onClick = {
                        runCore { if (playback.isPlaying) core.pause() else core.play() }
                        onTourAction("player-play")
                    },
                    enabled = hasTrack,
                    modifier = Modifier.tourTarget("player-play"),
                ) {
                    Icon(
                        imageVector = if (playback.isPlaying) ResonanceIcons.Pause else Icons.Filled.PlayArrow,
                        contentDescription = null,
                        modifier = Modifier.size(20.dp),
                    )
                    Spacer(modifier = Modifier.width(8.dp))
                    Text(if (playback.isPlaying) "Pause" else "Play")
                }
                IconButton(
                    onClick = { runCore { core.nextTrack() } },
                    enabled = hasTrack,
                ) {
                    Icon(
                        imageVector = ResonanceIcons.SkipNext,
                        contentDescription = "Next track",
                    )
                }
            }

            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                FilledTonalButton(
                    onClick = { runCore { core.toggleShuffle(System.nanoTime().toULong() or 1uL) } },
                    enabled = playback.queue.size > 1,
                ) {
                    Icon(ResonanceIcons.Shuffle, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(modifier = Modifier.width(6.dp))
                    Text(if (playback.shuffleEnabled) "Shuffle On" else "Shuffle Off")
                }
                FilledTonalButton(
                    onClick = { runCore { core.cycleRepeat() } },
                    enabled = hasTrack,
                ) {
                    Icon(ResonanceIcons.Repeat, contentDescription = null, modifier = Modifier.size(18.dp))
                    Spacer(modifier = Modifier.width(6.dp))
                    Text("Repeat: ${repeatLabel(playback.repeatMode)}")
                }
            }

            val activeReplayGain = playback.replayGainMode
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("ReplayGain", style = MaterialTheme.typography.labelMedium)
                SnapshotReplayGainMode.entries.forEach { mode ->
                    val selected = mode == activeReplayGain
                    FilterChip(
                        selected = selected,
                        onClick = { runCore { core.setReplayGainMode(mode) } },
                        label = { Text(replayGainModeLabel(mode)) },
                    )
                }
            }

            val activeQuality = library?.streamQuality ?: StreamQuality.Original
            val qualityOptions = listOf(
                StreamQuality.Original,
                StreamQuality.Mp3Transcode(128u),
                StreamQuality.Mp3Transcode(192u),
                StreamQuality.Mp3Transcode(320u),
            )
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Quality", style = MaterialTheme.typography.labelMedium)
                qualityOptions.forEach { quality ->
                    val selected = quality == activeQuality
                    FilterChip(
                        selected = selected,
                        onClick = { runCore { core.setStreamQuality(quality) } },
                        label = { Text(streamQualityLabel(quality)) },
                    )
                }
            }

            Text(
                "Queue (${playback.queue.size})",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics { heading() },
            )
            LazyColumn(
                modifier = Modifier
                    .fillMaxWidth()
                    .weight(1f)
                    .tourTarget("player-queue"),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (playback.queue.isEmpty()) {
                    item {
                        Text(
                            text = "Queue is empty. Choose an album to start listening.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                            modifier = Modifier.padding(vertical = 12.dp),
                        )
                    }
                }
                itemsIndexed(playback.queue) { index, item ->
                    val isCurrent = index == playback.queueIndex.toInt()
                    val unavailableOffline = !isOnline && item.id !in downloadedIds
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 48.dp)
                            .semantics { selected = isCurrent },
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
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                            if (unavailableOffline) {
                                Text(
                                    text = "Unavailable offline",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                        }
                        TextButton(
                            onClick = {
                                runCore { core.moveQueueItem(index.toUInt(), (index - 1).toUInt()) }
                                onTourAction("player-queue")
                            },
                            enabled = index > 0,
                            modifier = Modifier.semantics {
                                contentDescription = "Move ${item.title} up"
                            },
                        ) {
                            Text("Up")
                        }
                        TextButton(
                            onClick = {
                                runCore { core.removeQueueIndex(index.toUInt()) }
                                onTourAction("player-queue")
                            },
                            modifier = Modifier.semantics {
                                contentDescription = "Remove ${item.title} from queue"
                            },
                        ) {
                            Text("Remove")
                        }
                    }
                }
            }
        }
    }
}
