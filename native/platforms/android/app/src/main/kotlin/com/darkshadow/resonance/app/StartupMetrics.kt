package com.darkshadow.resonance.app

import android.os.Process
import android.os.SystemClock
import android.util.Log
import java.util.concurrent.atomic.AtomicBoolean

/**
 * Release-visible cold-start timings for the emulator baseline (tag `ResonanceStartup`).
 * `cachedBootstrapMs` is the warm DB/snapshot hydration; `processToFirstFrameMs` includes
 * process spawn and Compose's first frame.
 */
object StartupMetrics {
    private const val TAG = "ResonanceStartup"
    private var createStartedMs = 0L
    private var coreOpenedMs = 0L
    private var hydratedMs = 0L
    private val logged = AtomicBoolean(false)

    fun onApplicationCreateStart() {
        createStartedMs = SystemClock.uptimeMillis()
    }

    fun onCoreOpened() {
        coreOpenedMs = SystemClock.uptimeMillis()
    }

    fun onCoreHydrated() {
        hydratedMs = SystemClock.uptimeMillis()
    }

    fun onFirstFrame() {
        if (!logged.compareAndSet(false, true)) return
        val now = SystemClock.uptimeMillis()
        val processStart = Process.getStartUptimeMillis()
        if (createStartedMs == 0L) return
        val hydrated = hydratedMs.takeIf { it > 0L } ?: now
        val opened = coreOpenedMs.takeIf { it > 0L } ?: hydrated
        val bootstrap = hydrated - createStartedMs
        Log.i(
            TAG,
            "cachedBootstrapMs=$bootstrap coreHydratedMs=${opened - createStartedMs} " +
                "credentialRestoreMs=${hydrated - opened} appToFirstFrameMs=${now - createStartedMs} " +
                "processToFirstFrameMs=${now - processStart}",
        )
    }
}
