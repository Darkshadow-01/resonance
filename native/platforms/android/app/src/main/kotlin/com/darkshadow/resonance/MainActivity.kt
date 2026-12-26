package com.darkshadow.resonance

import android.os.Bundle
import android.view.Choreographer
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
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.audio.ResonanceAudioNative
import com.darkshadow.resonance.features.ContinuityFeatureScreen
import com.darkshadow.resonance.features.EqFeatureScreen
import com.darkshadow.resonance.features.LibraryFeatureScreen
import com.darkshadow.resonance.features.PlayerFeatureScreen

class MainActivity : ComponentActivity() {
    private val meterLongs = LongArray(4)
    private val meterFloats = FloatArray(2)
    private var frameCallback: Choreographer.FrameCallback? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as ResonanceApplication

        setContent {
            MaterialTheme {
                var selectedTab by remember { mutableIntStateOf(0) }

                // Poll Lane 3 atomic meters ONLY while the Player tab is visible.
                DisposableEffect(selectedTab) {
                    if (selectedTab == 1) {
                        val cb = object : Choreographer.FrameCallback {
                            override fun doFrame(frameTimeNanos: Long) {
                                ResonanceAudioNative.readMeters(meterLongs, meterFloats)
                                app.coreClient.updateFastMeters(
                                    positionMs = meterLongs[1],
                                    bufferedMs = meterLongs[2],
                                    peakLeft = meterFloats[0],
                                    peakRight = meterFloats[1],
                                )
                                Choreographer.getInstance().postFrameCallback(this)
                            }
                        }
                        frameCallback = cb
                        Choreographer.getInstance().postFrameCallback(cb)
                    }
                    onDispose {
                        frameCallback?.let { Choreographer.getInstance().removeFrameCallback(it) }
                        frameCallback = null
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
                            0 -> LibraryFeatureScreen(app.coreClient)
                            1 -> PlayerFeatureScreen(app.coreClient)
                            2 -> EqFeatureScreen(app.coreClient)
                            else -> ContinuityFeatureScreen()
                        }
                    }
                }
            }
        }
    }

    override fun onStop() {
        frameCallback?.let { Choreographer.getInstance().removeFrameCallback(it) }
        frameCallback = null
        super.onStop()
    }
}
