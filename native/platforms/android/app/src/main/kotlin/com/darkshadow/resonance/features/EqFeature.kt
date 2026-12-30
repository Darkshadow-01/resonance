package com.darkshadow.resonance.features

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.resonance.EqProfileSnapshot
import uniffi.resonance.OutputRuleSnapshot
import uniffi.resonance.SnapshotReplayGainMode
import java.util.Locale

/**
 * EQ screen reads/writes the real core singleton: band edits persist to SQLite
 * through `saveEqProfile`, and route rules are resolved by core on route change.
 */
@Composable
fun EqFeatureScreen(core: CoreClient) {
    val playback by core.playback.collectAsState()
    val library by core.library.collectAsState()
    val profiles = library?.eqProfiles.orEmpty()
    val rules = library?.outputRules.orEmpty()
    val activeId = playback?.activeEqProfileId ?: "flat"
    val scope = rememberCoroutineScope()
    fun runCore(block: () -> Unit) {
        scope.launch { runCatching { withContext(Dispatchers.IO) { block() } } }
    }
    var selectedId by remember { mutableStateOf<String?>(null) }
    var newProfileName by remember { mutableStateOf("") }
    val selected = profiles.firstOrNull { it.id == (selectedId ?: activeId) }
        ?: profiles.firstOrNull { it.id == activeId }
        ?: profiles.firstOrNull()

    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            modifier = Modifier
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
        Text(
            text = "5-Band Graphic EQ",
            style = MaterialTheme.typography.titleLarge,
            modifier = Modifier.semantics { heading() },
        )
        val activeName = profiles.firstOrNull { it.id == activeId }?.name ?: activeId
        Text(
            text = "Active profile: $activeName",
            style = MaterialTheme.typography.titleMedium,
        )
        playback?.signalSummary?.let { summary ->
            Text(text = summary, style = MaterialTheme.typography.labelMedium)
        }
        playback?.activeOutputRoute?.let { route ->
            Text(
                text = "Route: ${route.transport.uppercase(Locale.US)} · ${route.displayName} " +
                    "(${route.deviceKey}) · ${route.maxSampleRateHz.toInt() / 1_000} kHz",
                style = MaterialTheme.typography.labelMedium,
            )
        }

        if (selected == null) {
            Text("No EQ profiles loaded yet.", style = MaterialTheme.typography.bodyMedium)
            return@Column
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .horizontalScroll(rememberScrollState()),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            profiles.forEach { profile ->
                val isEditing = profile.id == selected.id
                val isActive = profile.id == activeId
                Button(
                    onClick = { selectedId = profile.id },
                    modifier = Modifier.semantics {
                        this.selected = isEditing
                        contentDescription = when {
                            isActive && isEditing -> "${profile.name}, active profile, selected"
                            isActive -> "${profile.name}, active profile"
                            isEditing -> "${profile.name}, selected"
                            else -> profile.name
                        }
                    },
                ) {
                    val marker = when {
                        isActive -> "● "
                        isEditing -> "▸ "
                        else -> ""
                    }
                    Text("$marker${profile.name}")
                }
            }
        }

        Text(
            text = if (selected.id == activeId) {
                "Editing active profile: ${selected.name}"
            } else {
                "Editing ${selected.name} (not active on this route)"
            },
            style = MaterialTheme.typography.labelLarge,
        )

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            OutlinedTextField(
                value = newProfileName,
                onValueChange = { if (it.length <= 64) newProfileName = it },
                label = { Text("New profile name") },
                singleLine = true,
                modifier = Modifier
                    .weight(1f)
                    .semantics { contentDescription = "New profile name" },
            )
            Button(
                enabled = newProfileName.isNotBlank(),
                onClick = {
                    val name = newProfileName.trim().take(64)
                    val id = uniqueProfileId(name, profiles.map { it.id }.toSet())
                    runCore {
                        core.saveEqProfile(
                            selected.copy(
                                id = id,
                                name = name,
                                enabled = true,
                                updatedHlc = System.currentTimeMillis().toULong(),
                            ),
                        )
                    }
                    selectedId = id
                    newProfileName = ""
                },
            ) {
                Text("Create")
            }
        }

        TogglePreferenceRow(
            title = "Enable EQ",
            description = "Apply this profile to playback on the active output route.",
            checked = selected.enabled,
            onCheckedChange = { enabled ->
                runCore {
                    core.saveEqProfile(
                        selected.copy(
                            enabled = enabled,
                            updatedHlc = System.currentTimeMillis().toULong(),
                        ),
                    )
                }
            },
        )
        TogglePreferenceRow(
            title = "Auto-headroom preamp",
            description = "Lower gain automatically to prevent clipping when bands are boosted.",
            checked = selected.autoPreamp,
            onCheckedChange = { autoPreamp ->
                runCore {
                    core.saveEqProfile(
                        selected.copy(
                            autoPreamp = autoPreamp,
                            updatedHlc = System.currentTimeMillis().toULong(),
                        ),
                    )
                }
            },
        )

        var draftGains by remember(selected.id, selected.updatedHlc) {
            mutableStateOf(selected.bands.map { it.gainDb })
        }
        selected.bands.forEachIndexed { index, band ->
            val gain = draftGains.getOrElse(index) { band.gainDb }
            Text(
                text = "${bandLabel(band.freqHz)}: ${String.format(Locale.US, "%.1f", gain)} dB",
                style = MaterialTheme.typography.bodyMedium,
            )
            Slider(
                value = gain,
                onValueChange = { next ->
                    draftGains = draftGains.toMutableList().also { it[index] = next }
                },
                onValueChangeFinished = {
                    val updatedBands = selected.bands.mapIndexed { bandIndex, existing ->
                        existing.copy(
                            gainDb = draftGains.getOrElse(bandIndex) { existing.gainDb },
                        )
                    }
                    runCore {
                        core.saveEqProfile(
                            selected.copy(
                                bands = updatedBands,
                                updatedHlc = System.currentTimeMillis().toULong(),
                            ),
                        )
                    }
                },
                valueRange = -12f..12f,
                modifier = Modifier
                    .fillMaxWidth()
                    .semantics {
                        contentDescription = "${bandLabel(band.freqHz)} gain"
                    },
            )
        }

        playback?.activeOutputRoute?.let { route ->
            Button(
                modifier = Modifier.fillMaxWidth(),
                onClick = {
                    runCore {
                        core.saveOutputRule(
                            OutputRuleSnapshot(
                                id = "transport-${route.transport}",
                                transportPattern = route.transport,
                                devicePattern = "*",
                                eqProfileId = selected.id,
                                replayGainMode = playback?.replayGainMode ?: SnapshotReplayGainMode.ALBUM,
                                updatedHlc = System.currentTimeMillis().toULong(),
                            ),
                        )
                    }
                    selectedId = selected.id
                },
            ) {
                Text("Use ${selected.name} for ${route.transport.uppercase(Locale.US)} outputs")
            }
        }

        if (rules.isNotEmpty()) {
            Text(
                "Route rules",
                style = MaterialTheme.typography.titleSmall,
                modifier = Modifier.semantics { heading() },
            )
            rules.forEach { rule ->
                val profileName = profiles.firstOrNull { it.id == rule.eqProfileId }?.name
                    ?: rule.eqProfileId
                val rgLabel = rule.replayGainMode?.let { " · ReplayGain ${replayGainModeLabel(it)}" } ?: ""
                Text(
                    text = "${rule.transportPattern.uppercase(Locale.US)}/${rule.devicePattern} → $profileName$rgLabel",
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        }
    }
}

private fun bandLabel(freqHz: Float): String =
    if (freqHz >= 1_000f) {
        "${String.format(Locale.US, "%.1f", freqHz / 1_000f)} kHz"
    } else {
        "${freqHz.toInt()} Hz"
    }

private fun uniqueProfileId(name: String, existing: Set<String>): String {
    val base = buildString {
        for (ch in name.lowercase(Locale.US)) {
            if (ch.isLetterOrDigit()) {
                append(ch)
            } else if (isNotEmpty() && last() != '-') {
                append('-')
            }
        }
    }.trim('-').ifEmpty { "profile" }
    var candidate = base
    var suffix = 2
    while (candidate in existing) {
        candidate = "$base-$suffix"
        suffix++
    }
    return candidate
}
