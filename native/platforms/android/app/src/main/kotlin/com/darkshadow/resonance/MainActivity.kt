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
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.lifecycle.compose.LifecycleStartEffect
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.audio.FastMeterPoller
import com.darkshadow.resonance.features.EqFeatureScreen
import com.darkshadow.resonance.features.GuidedTourOverlay
import com.darkshadow.resonance.features.LibraryFeatureScreen
import com.darkshadow.resonance.features.LocalTourTargets
import com.darkshadow.resonance.features.MiniPlayerBar
import com.darkshadow.resonance.features.OfflineBanner
import com.darkshadow.resonance.features.OnboardingFeatureScreen
import com.darkshadow.resonance.features.PlayerFeatureScreen
import com.darkshadow.resonance.features.SettingsFeatureScreen
import com.darkshadow.resonance.features.TourTargets
import com.darkshadow.resonance.features.tourTarget
import com.darkshadow.resonance.platform.OnboardingStatus
import com.darkshadow.resonance.platform.OnboardingStep
import com.darkshadow.resonance.platform.OnboardingStore
import com.darkshadow.resonance.platform.TOUR_STEPS
import com.darkshadow.resonance.platform.TourStatus
import com.darkshadow.resonance.platform.TourStore

class MainActivity : ComponentActivity() {
    override fun onResume() {
        super.onResume()
        (application as? ResonanceApplication)?.requestOutboxFlush()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        val app = application as ResonanceApplication
        val onboardingStore = OnboardingStore(applicationContext)
        val tourStore = TourStore(applicationContext)

        setContent {
            MaterialTheme {
                val onboarding by onboardingStore.state.collectAsState()
                val tourState by tourStore.state.collectAsState()
                val library by app.coreClient.library.collectAsState()
                val isOnline by app.platformServices.isOnline.collectAsState()
                var selectedTab by remember { mutableIntStateOf(0) }
                var replayRequested by rememberSaveable { mutableStateOf(false) }
                LaunchedEffect(onboarding.status) {
                    if (onboarding.status != OnboardingStatus.PENDING) replayRequested = false
                }
                val onboardingInProgress =
                    replayRequested ||
                        onboarding.step != OnboardingStep.WELCOME ||
                        onboarding.path != null
                val showOnboarding = onboarding.status == OnboardingStatus.PENDING &&
                    (library?.activeServerId == null || onboardingInProgress)
                val onTourAction: (String) -> Unit = { key ->
                    val current = tourStore.get()
                    val step = TOUR_STEPS.getOrNull(current.stepIndex)
                    if (current.status == TourStatus.ACTIVE && step?.targetKey == key) {
                        tourStore.advance()
                    }
                }

                if (showOnboarding) {
                    OnboardingFeatureScreen(
                        core = app.coreClient,
                        credentialStore = app.credentialStore,
                        onboardingStore = onboardingStore,
                        isOnline = isOnline,
                    )
                } else {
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
                    val playback by app.coreClient.playback.collectAsState()
                    val hasTrack = playback?.currentTrackId != null

                    // Poll Lane 3 atomic meters only while player UI (full screen or mini) is visible.
                    LifecycleStartEffect(selectedTab, hasTrack) {
                        if (selectedTab == 1 || hasTrack) {
                            meterPoller.start()
                            onStopOrDispose { meterPoller.stop() }
                        } else {
                            onStopOrDispose { }
                        }
                    }

                    val tourTargets = remember { TourTargets() }
                    LaunchedEffect(Unit) {
                        if (onboardingStore.consumeTourPending()) tourStore.replay()
                    }

                    CompositionLocalProvider(LocalTourTargets provides tourTargets) {
                        Box(modifier = Modifier.fillMaxSize()) {
                            Scaffold(
                                topBar = { OfflineBanner(isOnline) },
                                bottomBar = {
                                    Column {
                                        MiniPlayerBar(app.coreClient)
                                        NavigationBar {
                                            NavigationBarItem(
                                                selected = selectedTab == 0,
                                                onClick = {
                                                    selectedTab = 0
                                                    onTourAction("nav-library")
                                                },
                                                icon = { Text("L") },
                                                label = { Text("Library") },
                                                modifier = Modifier.tourTarget("nav-library"),
                                            )
                                            NavigationBarItem(
                                                selected = selectedTab == 1,
                                                onClick = {
                                                    selectedTab = 1
                                                    onTourAction("nav-player")
                                                },
                                                icon = { Text("P") },
                                                label = { Text("Player") },
                                                modifier = Modifier.tourTarget("nav-player"),
                                            )
                                            NavigationBarItem(
                                                selected = selectedTab == 2,
                                                onClick = { selectedTab = 2 },
                                                icon = { Text("EQ") },
                                                label = { Text("EQ") },
                                            )
                                            NavigationBarItem(
                                                selected = selectedTab == 3,
                                                onClick = {
                                                    selectedTab = 3
                                                    onTourAction("nav-settings")
                                                },
                                                icon = { Text("S") },
                                                label = { Text("Settings") },
                                                modifier = Modifier.tourTarget("nav-settings"),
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
                                        0 -> LibraryFeatureScreen(
                                            app.coreClient,
                                            app.credentialStore,
                                            isOnline,
                                        )
                                        1 -> PlayerFeatureScreen(
                                            app.coreClient,
                                            isOnline,
                                            onTourAction = onTourAction,
                                        )
                                        2 -> EqFeatureScreen(app.coreClient)
                                        else -> SettingsFeatureScreen(
                                            app.coreClient,
                                            onReplayOnboarding = {
                                                selectedTab = 0
                                                replayRequested = true
                                                onboardingStore.replay()
                                            },
                                            tourState = tourState,
                                            onReplayTour = {
                                                selectedTab = 0
                                                tourStore.replay()
                                            },
                                            onResumeTour = {
                                                selectedTab = when (tourStore.get().stepIndex) {
                                                    2, 3 -> 1
                                                    else -> 0
                                                }
                                                tourStore.resume()
                                            },
                                        )
                                    }
                                }
                            }
                            GuidedTourOverlay(
                                state = tourState,
                                targets = tourTargets,
                                onAdvance = { tourStore.advance() },
                                onPause = { tourStore.pause() },
                                onResume = { tourStore.resume() },
                                onSkip = { tourStore.skip() },
                            )
                        }
                    }
                }
            }
        }
    }
}
