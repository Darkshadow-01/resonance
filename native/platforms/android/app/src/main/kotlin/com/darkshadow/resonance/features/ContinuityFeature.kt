package com.darkshadow.resonance.features

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun ContinuityFeatureScreen() {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text("Devices", style = MaterialTheme.typography.titleLarge)
        Text(
            text = "This device is active. Configure an optional Continuity Relay for live HLC queue handoff or use OpenSubsonic playQueue.",
            style = MaterialTheme.typography.bodyMedium,
        )
        // TODO: Bind to ContinuitySnapshot.active_device with explicit tap-to-transfer action.
    }
}
