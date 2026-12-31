package com.darkshadow.resonance.features

import android.content.Context
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.core.safeCoreErrorMessage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.resonance.LocalTrackInput
import uniffi.resonance.SnapshotPlaybackPhase
import java.io.BufferedOutputStream
import java.io.File
import kotlin.math.PI
import kotlin.math.min
import kotlin.math.sin

internal data class DemoTrackSpec(
    val id: String,
    val title: String,
    val artist: String,
    val album: String,
    val frequencyHz: Double,
    val durationSeconds: Int,
)

internal val DEMO_TRACKS = listOf(
    DemoTrackSpec(
        id = "demo-tidal-rooms",
        title = "Tidal Rooms",
        artist = "Demo Ensemble",
        album = "Built-in Demo",
        frequencyHz = 220.0,
        durationSeconds = 6,
    ),
    DemoTrackSpec(
        id = "demo-glass-harbor",
        title = "Glass Harbor",
        artist = "Demo Ensemble",
        album = "Built-in Demo",
        frequencyHz = 277.18,
        durationSeconds = 6,
    ),
    DemoTrackSpec(
        id = "demo-lantern",
        title = "Lantern Drift",
        artist = "Demo Ensemble",
        album = "Built-in Demo",
        frequencyHz = 329.63,
        durationSeconds = 6,
    ),
)

private val demoFileLock = Any()

/** Generates small local WAV fixtures once so the demo catalog plays offline. */
internal fun ensureDemoFiles(context: Context): List<Pair<DemoTrackSpec, File>> =
    synchronized(demoFileLock) {
        val dir = File(context.filesDir, "resonance_demo").apply { mkdirs() }
        DEMO_TRACKS.map { spec ->
            val file = File(dir, "${spec.id}.wav")
            if (!file.exists() || file.length() <= 44L) {
                val tmp = File(dir, "${spec.id}.tmp")
                writeToneWav(tmp, spec.frequencyHz, spec.durationSeconds)
                if (!tmp.renameTo(file)) {
                    tmp.copyTo(file, overwrite = true)
                    tmp.delete()
                }
            }
            spec to file
        }
    }

private fun writeToneWav(file: File, frequencyHz: Double, durationSeconds: Int) {
    val sampleRate = 22_050
    val samples = sampleRate * durationSeconds
    val dataBytes = samples * 2
    val out = BufferedOutputStream(file.outputStream())
    fun le16(value: Int) {
        out.write(value and 0xff)
        out.write((value shr 8) and 0xff)
    }
    fun le32(value: Int) {
        out.write(value and 0xff)
        out.write((value shr 8) and 0xff)
        out.write((value shr 16) and 0xff)
        out.write((value shr 24) and 0xff)
    }
    out.write("RIFF".toByteArray())
    le32(36 + dataBytes)
    out.write("WAVE".toByteArray())
    out.write("fmt ".toByteArray())
    le32(16)
    le16(1)
    le16(1)
    le32(sampleRate)
    le32(sampleRate * 2)
    le16(2)
    le16(16)
    out.write("data".toByteArray())
    le32(dataBytes)
    val fadeSamples = sampleRate / 20
    for (i in 0 until samples) {
        val envelope = min(i, samples - i).coerceAtMost(fadeSamples).toDouble() / fadeSamples
        val wave = sin(2.0 * PI * frequencyHz * i / sampleRate) * 0.25 * Short.MAX_VALUE
        le16((wave * envelope).toInt() and 0xffff)
    }
    out.close()
}

@Composable
fun DemoFeatureScreen(
    core: CoreClient,
    onExitDemo: () -> Unit,
) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val playback by core.playback.collectAsState()
    var files by remember { mutableStateOf<List<Pair<DemoTrackSpec, File>>>(emptyList()) }
    var error by remember { mutableStateOf<String?>(null) }
    var starting by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        val outcome = runCatching {
            withContext(Dispatchers.IO) { ensureDemoFiles(context) }
        }
        outcome.onSuccess { files = it }
            .onFailure { error = "Could not prepare the demo library." }
    }

    fun playAt(index: Int) {
        if (starting || index !in files.indices) return
        starting = true
        error = null
        val inputs = files.map { (spec, file) ->
            LocalTrackInput(
                trackId = spec.id,
                title = spec.title,
                artist = spec.artist,
                album = spec.album,
                coverArtId = null,
                durationMs = (spec.durationSeconds * 1000).toULong(),
                path = file.absolutePath,
                hintExt = "wav",
                replayGainLinear = 1.0f,
            )
        }
        scope.launch {
            val outcome = runCatching {
                withContext(Dispatchers.IO) { core.loadLocalQueue(inputs, index.toUInt()) }
            }
            starting = false
            outcome.onFailure { err ->
                error = safeCoreErrorMessage(err, "Could not start demo playback.")
            }
        }
    }

    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            modifier = Modifier
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        "Demo library",
                        style = MaterialTheme.typography.headlineSmall,
                        modifier = Modifier.semantics { heading() },
                    )
                    Text(
                        "Built-in demo catalog — plays offline, no server or account needed.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }
                TextButton(
                    onClick = {
                        scope.launch {
                            runCatching {
                                withContext(Dispatchers.IO) {
                                    runCatching { core.pause() }
                                    File(context.filesDir, "resonance_demo").deleteRecursively()
                                }
                            }
                            onExitDemo()
                        }
                    },
                ) {
                    Text("Exit demo")
                }
            }

            error?.let { message ->
                Text(
                    message,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.error,
                )
            }

            val currentId = playback?.currentTrackId
            val demoPlaying = currentId != null && DEMO_TRACKS.any { it.id == currentId }
            if (demoPlaying) {
                Card(modifier = Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            "Now playing: ${playback?.title.orEmpty()}",
                            style = MaterialTheme.typography.titleSmall,
                        )
                        Text(
                            "${playback?.artist.orEmpty()} · ${
                                phaseLabel(playback?.phase ?: SnapshotPlaybackPhase.IDLE)
                            }",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        val playing = playback?.phase == SnapshotPlaybackPhase.PLAYING
                        Button(
                            onClick = {
                                scope.launch {
                                    val outcome = runCatching {
                                        withContext(Dispatchers.IO) {
                                            if (playing) core.pause() else core.play()
                                        }
                                    }
                                    outcome.onFailure { err ->
                                        error = safeCoreErrorMessage(err, "Playback control failed.")
                                    }
                                }
                            },
                        ) {
                            Text(if (playing) "Pause" else "Play")
                        }
                    }
                }
            }

            Card(modifier = Modifier.fillMaxWidth()) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text("Sample albums", style = MaterialTheme.typography.titleSmall)
                    files.forEachIndexed { index, (spec, _) ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .heightIn(min = 56.dp)
                                .clickable(enabled = !starting, role = Role.Button) {
                                    playAt(index)
                                }
                                .padding(vertical = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(spec.title, style = MaterialTheme.typography.bodyLarge)
                                Text(
                                    "${spec.artist} · ${spec.album}",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                                )
                            }
                            Button(
                                onClick = { playAt(index) },
                                enabled = !starting,
                                modifier = Modifier.semantics {
                                    contentDescription = "Play ${spec.title}"
                                },
                            ) {
                                Text("Play")
                            }
                        }
                    }
                }
            }
        }
    }
}
