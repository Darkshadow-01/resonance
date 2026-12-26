package com.darkshadow.resonance.features

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient

@Composable
fun EqFeatureScreen(core: CoreClient) {
    val playback by core.playback.collectAsState()
    var enabled by remember { mutableStateOf(false) }
    var autoPreamp by remember { mutableStateOf(true) }
    val band60 = remember { mutableFloatStateOf(0f) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            "Equalizer · Route: ${playback?.activeEqProfileId ?: "…"}",
            style = MaterialTheme.typography.titleMedium,
        )
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Enable EQ")
            Switch(checked = enabled, onCheckedChange = { enabled = it })
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Auto-headroom preamp")
            Switch(checked = autoPreamp, onCheckedChange = { autoPreamp = it })
        }
        Text("60 Hz: ${"%.1f".format(band60.floatValue)} dB")
        Slider(
            value = band60.floatValue,
            onValueChange = { band60.floatValue = it },
            valueRange = -12f..12f,
        )
        // TODO: Add 16-band parametric Compose Canvas curve editor + AutoEQ preset import/export.
    }
}
