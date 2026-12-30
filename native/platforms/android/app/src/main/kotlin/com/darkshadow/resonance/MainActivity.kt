package com.darkshadow.resonance

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.LifecycleStartEffect
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.audio.FastMeterPoller
import com.darkshadow.resonance.features.EqFeatureScreen
import com.darkshadow.resonance.features.LibraryFeatureScreen
import com.darkshadow.resonance.features.MiniPlayerBar
import com.darkshadow.resonance.features.OfflineBanner
import com.darkshadow.resonance.features.PlayerFeatureScreen
import com.darkshadow.resonance.features.SettingsFeatureScreen

class MainActivity : ComponentActivity() {
    override fun onResume() {
        super.onResume()
        (application as? ResonanceApplication)?.requestOutboxFlush()
    }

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
                val playback by app.coreClient.playback.collectAsState()
                val hasTrack = playback?.currentTrackId != null
                val isOnline by app.platformServices.isOnline.collectAsState()

                // Poll Lane 3 atomic meters only while player UI (full screen or mini) is visible.
                LifecycleStartEffect(selectedTab, hasTrack) {
                    if (selectedTab == 1 || hasTrack) {
                        meterPoller.start()
                        onStopOrDispose { meterPoller.stop() }
                    } else {
                        onStopOrDispose { }
                    }
                }

                Scaffold(
                    topBar = { OfflineBanner(isOnline) },
                    bottomBar = {
                        Column {
                            MiniPlayerBar(app.coreClient)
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
                                    icon = { Text("S") },
                                    label = { Text("Settings") },
                                )
                            }
                        }
                    },
                ) { padding ->
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(padding),
                    ) {
                        when (selectedTab) {
                            0 -> LibraryFeatureScreen(app.coreClient, app.credentialStore, isOnline)
                            1 -> PlayerFeatureScreen(app.coreClient, isOnline)
                            2 -> EqFeatureScreen(app.coreClient)
                            else -> SettingsFeatureScreen(app.coreClient)
                        }
                    }
                }
            }
        }
    }
}
