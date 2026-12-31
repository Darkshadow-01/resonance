package com.darkshadow.resonance

import android.os.Bundle
import android.view.ViewTreeObserver
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Scaffold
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
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleStartEffect
import com.darkshadow.resonance.app.ResonanceApplication
import com.darkshadow.resonance.app.StartupMetrics
import com.darkshadow.resonance.audio.FastMeterPoller
import com.darkshadow.resonance.features.DemoFeatureScreen
import com.darkshadow.resonance.features.EqFeatureScreen
import com.darkshadow.resonance.features.GuidedTourOverlay
import com.darkshadow.resonance.features.LibraryFeatureScreen
import com.darkshadow.resonance.features.LocalTourTargets
import com.darkshadow.resonance.features.MainDestination
import com.darkshadow.resonance.features.MainNavigationBar
import com.darkshadow.resonance.features.MainNavigationRail
import com.darkshadow.resonance.features.MiniPlayerBar
import com.darkshadow.resonance.features.OfflineBanner
import com.darkshadow.resonance.features.OnboardingFeatureScreen
import com.darkshadow.resonance.features.PlayerFeatureScreen
import com.darkshadow.resonance.features.SettingsFeatureScreen
import com.darkshadow.resonance.features.TourTargets
import com.darkshadow.resonance.platform.OnboardingPath
import com.darkshadow.resonance.platform.OnboardingStatus
import com.darkshadow.resonance.platform.OnboardingStep
import com.darkshadow.resonance.platform.OnboardingStore
import com.darkshadow.resonance.platform.TOUR_STEPS
import com.darkshadow.resonance.platform.TourStatus
import com.darkshadow.resonance.platform.TourStore
import com.darkshadow.resonance.ui.theme.ResonanceTheme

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

        val decorView = window.decorView
        val firstDrawListener = object : ViewTreeObserver.OnDrawListener {
            override fun onDraw() {
                StartupMetrics.onFirstFrame()
                decorView.post { decorView.viewTreeObserver.removeOnDrawListener(this) }
            }
        }
        decorView.viewTreeObserver.addOnDrawListener(firstDrawListener)

        setContent {
            ResonanceTheme {
                val onboarding by onboardingStore.state.collectAsState()
                val tourState by tourStore.state.collectAsState()
                val library by app.coreClient.library.collectAsState()
                val isOnline by app.platformServices.isOnline.collectAsState()
                var selectedTab by rememberSaveable { mutableIntStateOf(0) }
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
                val showDemo = !showOnboarding &&
                    onboarding.status == OnboardingStatus.COMPLETED &&
                    onboarding.path == OnboardingPath.DEMO && library?.activeServerId == null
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
                } else if (showDemo) {
                    DemoFeatureScreen(
                        core = app.coreClient,
                        onExitDemo = {
                            onboardingStore.replay()
                            tourStore.clear()
                        },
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
                        if (selectedTab == MainDestination.PLAYER.ordinal || hasTrack) {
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
                            BoxWithConstraints(modifier = Modifier.fillMaxSize()) {
                                val useRail = maxWidth >= 600.dp
                                Row(modifier = Modifier.fillMaxSize()) {
                                    if (useRail) {
                                        MainNavigationRail(
                                            selectedIndex = selectedTab,
                                            onSelect = { selectedTab = it },
                                            onTourAction = onTourAction,
                                            modifier = Modifier.fillMaxHeight(),
                                        )
                                    }
                                    Box(modifier = Modifier.weight(1f)) {
                                        Scaffold(
                                            topBar = { OfflineBanner(isOnline) },
                                            bottomBar = {
                                                Column {
                                                    MiniPlayerBar(app.coreClient)
                                                    if (!useRail) {
                                                        MainNavigationBar(
                                                            selectedIndex = selectedTab,
                                                            onSelect = { selectedTab = it },
                                                            onTourAction = onTourAction,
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
                                                when (MainDestination.entries[selectedTab]) {
                                                    MainDestination.LIBRARY -> LibraryFeatureScreen(
                                                        app.coreClient,
                                                        app.credentialStore,
                                                        isOnline,
                                                    )
                                                    MainDestination.PLAYER -> PlayerFeatureScreen(
                                                        app.coreClient,
                                                        isOnline,
                                                        onTourAction = onTourAction,
                                                    )
                                                    MainDestination.EQ -> EqFeatureScreen(app.coreClient)
                                                    MainDestination.SETTINGS -> SettingsFeatureScreen(
                                                        app.coreClient,
                                                        onReplayOnboarding = {
                                                            selectedTab = MainDestination.LIBRARY.ordinal
                                                            replayRequested = true
                                                            onboardingStore.replay()
                                                        },
                                                        tourState = tourState,
                                                        onReplayTour = {
                                                            selectedTab = MainDestination.LIBRARY.ordinal
                                                            tourStore.replay()
                                                        },
                                                        onResumeTour = {
                                                            selectedTab = when (tourStore.get().stepIndex) {
                                                                2, 3 -> MainDestination.PLAYER.ordinal
                                                                else -> MainDestination.LIBRARY.ordinal
                                                            }
                                                            tourStore.resume()
                                                        },
                                                    )
                                                }
                                            }
                                        }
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
