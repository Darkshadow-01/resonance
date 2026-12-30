package com.darkshadow.resonance.features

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
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.core.safeCoreErrorMessage
import com.darkshadow.resonance.platform.TOUR_STEPS
import com.darkshadow.resonance.platform.TourState
import com.darkshadow.resonance.platform.TourStatus
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.resonance.StreamQuality
import java.util.Locale

internal const val BYTES_PER_GB = 1024.0 * 1024.0 * 1024.0
internal const val MAX_CAP_GB = 1024.0
internal val DEFAULT_CAP_BYTES = (10.0 * BYTES_PER_GB).toULong()

internal val qualityOptions = listOf(
    StreamQuality.Original,
    StreamQuality.Mp3Transcode(128u),
    StreamQuality.Mp3Transcode(192u),
    StreamQuality.Mp3Transcode(320u),
)

@Composable
fun SettingsFeatureScreen(
    core: CoreClient,
    onReplayOnboarding: () -> Unit = {},
    tourState: TourState = TourState(),
    onReplayTour: () -> Unit = {},
    onResumeTour: () -> Unit = {},
) {
    val library by core.library.collectAsState()
    val scope = rememberCoroutineScope()

    val quality = library?.streamQuality ?: StreamQuality.Original
    val wifiOnly = library?.wifiOnlyDownloads ?: true
    val requireHttps = library?.requireHttps ?: true
    val scrobble = library?.scrobbleEnabled ?: false
    val capBytes = library?.downloadStorageCapBytes ?: DEFAULT_CAP_BYTES

    var capInput by remember { mutableStateOf(formatCapGb(capBytes)) }
    var capDirty by remember { mutableStateOf(false) }
    var capMessage by remember { mutableStateOf<String?>(null) }
    var capError by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(capBytes) {
        if (!capDirty) capInput = formatCapGb(capBytes)
    }

    fun runPreference(block: () -> Unit) {
        scope.launch {
            val outcome = runCatching {
                withContext(Dispatchers.IO) { block() }
            }
            outcome.onFailure { error ->
                capError = safeCoreErrorMessage(error, "Unable to update preference.")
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
        Text(
            "Settings",
            style = MaterialTheme.typography.headlineSmall,
            modifier = Modifier.semantics { heading() },
        )

        Text(
            "Playback",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            "Stream quality",
            style = MaterialTheme.typography.titleSmall,
        )
        Text(
            "Original streams the full file without transcoding. Lower bitrate options save bandwidth.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Column(modifier = Modifier.selectableGroup()) {
            qualityOptions.forEach { option ->
                val selected = option == quality
                val label = streamQualityLabel(option)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .selectable(
                            selected = selected,
                            role = Role.RadioButton,
                            onClick = {
                                if (!selected) runPreference { core.setStreamQuality(option) }
                            },
                        )
                        .semantics { contentDescription = label }
                        .heightIn(min = 48.dp)
                        .padding(vertical = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    RadioButton(selected = selected, onClick = null)
                    Text(label, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }

        HorizontalDivider()

        Text(
            "Downloads",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.semantics { heading() },
        )
        TogglePreferenceRow(
            title = "Wi-Fi-only downloads",
            description = "Keep offline Downloads off cellular/metered connections. On by default; " +
                "turn this off to allow downloads over metered data.",
            checked = wifiOnly,
            onCheckedChange = { runPreference { core.setWifiOnlyDownloads(it) } },
        )

        Text(
            "Cache cap (GB)",
            style = MaterialTheme.typography.titleSmall,
        )
        Text(
            "Cap offline Downloads at 10 GB by default. Lowering the cap evicts the oldest unpinned files.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            OutlinedTextField(
                value = capInput,
                onValueChange = {
                    capInput = it
                    capDirty = true
                    capMessage = null
                    capError = null
                },
                label = { Text("Cache cap (GB)") },
                singleLine = true,
                modifier = Modifier
                    .weight(1f)
                    .semantics { contentDescription = "Cache cap (GB)" },
            )
            Button(
                onClick = {
                    val gb = capInput.trim().toDoubleOrNull()
                    if (gb == null || !gb.isFinite() || gb <= 0.0 || gb > MAX_CAP_GB) {
                        capError = "Enter a cache cap greater than 0 and at most 1024 GB."
                    } else {
                        capError = null
                        capMessage = null
                        scope.launch {
                            val outcome = runCatching {
                                withContext(Dispatchers.IO) {
                                    core.setDownloadStorageCapBytes((gb * BYTES_PER_GB).toULong())
                                }
                            }
                            outcome.onSuccess {
                                capDirty = false
                                capInput = formatGbNumber(gb)
                                capMessage = "Cache cap set to ${formatGbNumber(gb)} GB."
                            }.onFailure { error ->
                                capError = safeCoreErrorMessage(error, "Unable to update cache cap.")
                            }
                        }
                    }
                },
            ) {
                Text("Save cap")
            }
        }
        capMessage?.let { message ->
            Text(message, style = MaterialTheme.typography.bodySmall)
        }
        capError?.let { message ->
            Text(
                message,
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.error,
            )
        }

        HorizontalDivider()

        Text(
            "Privacy & security",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.semantics { heading() },
        )
        TogglePreferenceRow(
            title = "Require HTTPS",
            description = "Refuse logins to public servers over plain HTTP (the default). " +
                "Loopback/LAN servers take a one-time per-server acknowledgement.",
            checked = requireHttps,
            onCheckedChange = { runPreference { core.setRequireHttps(it) } },
        )
        TogglePreferenceRow(
            title = "Scrobble plays",
            description = "Off by default. Enabling this is an explicit opt-in to submitting plays " +
                "to your server's scrobbler (Last.fm / play counts) after half the track or 4 minutes.",
            checked = scrobble,
            onCheckedChange = { runPreference { core.setScrobbleEnabled(it) } },
        )
        if (library?.cleartextHttp == true) {
            Text(
                "Cleartext HTTP active for this server",
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.error,
            )
        }

        HorizontalDivider()

        Text(
            "Setup walkthrough",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            "Replay server setup, library sync and the default preferences walkthrough.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Button(
            onClick = onReplayOnboarding,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("Replay onboarding")
        }

        HorizontalDivider()

        Text(
            "Guided tour",
            style = MaterialTheme.typography.titleMedium,
            modifier = Modifier.semantics { heading() },
        )
        Text(
            "Replay the in-app coachmarks for the library, navigation, player, queue and settings.",
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (tourState.status == TourStatus.PAUSED || tourState.status == TourStatus.SKIPPED) {
                Button(
                    onClick = onResumeTour,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Text("Resume tour · step ${tourState.stepIndex + 1} of ${TOUR_STEPS.size}")
                }
            }
            Button(
                onClick = onReplayTour,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text("Replay tour")
            }
        }
        }
    }
}

@Composable
internal fun TogglePreferenceRow(
    title: String,
    description: String = "",
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 48.dp)
            .toggleable(
                value = checked,
                role = Role.Switch,
                onValueChange = onCheckedChange,
            )
            .semantics { contentDescription = title }
            .padding(vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.titleSmall)
            if (description.isNotBlank()) {
                Text(
                    description,
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
        }
        Switch(checked = checked, onCheckedChange = null)
    }
}

internal fun formatCapGb(bytes: ULong): String =
    formatGbNumber(bytes.toDouble() / BYTES_PER_GB)

internal fun formatGbNumber(gb: Double): String =
    if (gb == gb.toLong().toDouble()) {
        gb.toLong().toString()
    } else {
        String.format(Locale.US, "%.2f", gb).trimEnd('0').trimEnd('.')
    }
