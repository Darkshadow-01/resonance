package com.darkshadow.resonance

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.LifecycleStartEffect
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.audio.FastMeterPoller
import com.darkshadow.resonance.features.ContinuityFeatureScreen
import com.darkshadow.resonance.features.EqFeatureScreen
import com.darkshadow.resonance.features.LibraryFeatureScreen
import com.darkshadow.resonance.features.PlayerFeatureScreen

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as ResonanceApplication

        setContent {
            MaterialTheme {
                val meterPoller = remember {
                    FastMeterPoller { positionMs, bufferedMs, peakLeft, peakRight ->
                        app.coreClient.updateFastMeters(
                            positionMs = positionMs,
                            bufferedMs = bufferedMs,
                            peakLeft = peakLeft,
                            peakRight = peakRight,
                        )
                    }
                }
                var selectedTab by remember { mutableIntStateOf(0) }

                // Poll Lane 3 atomic meters ONLY while the Player tab is visible and STARTED.
                LifecycleStartEffect(selectedTab) {
                    if (selectedTab == 1) {
                        meterPoller.start()
                        onStopOrDispose { meterPoller.stop() }
                    } else {
                        onStopOrDispose { }
                    }
                }

                Scaffold(
                    bottomBar = {
                        NavigationBar {
                            NavigationBarItem(
                                selected = selectedTab == 0,
                                onClick = { selectedTab = 0 },
                                icon = { Text("L") },
                                label = { Text("Library") },
                            )
                            NavigationBarItem(
                                selected = selectedTab == 1,
                                onClick = { selectedTab = 1 },
                                icon = { Text("P") },
                                label = { Text("Player") },
                            )
                            NavigationBarItem(
                                selected = selectedTab == 2,
                                onClick = { selectedTab = 2 },
                                icon = { Text("EQ") },
                                label = { Text("EQ") },
                            )
                            NavigationBarItem(
                                selected = selectedTab == 3,
                                onClick = { selectedTab = 3 },
                                icon = { Text("D") },
                                label = { Text("Devices") },
                            )
                        }
                    },
                ) { padding ->
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(padding),
                    ) {
                        when (selectedTab) {
                            0 -> LibraryFeatureScreen(app.coreClient, app.credentialStore)
                            1 -> PlayerFeatureScreen(app.coreClient)
                            2 -> EqFeatureScreen(app.coreClient)
                            else -> ContinuityFeatureScreen()
                        }
                    }
                }
            }
        }
    }
}
