package com.darkshadow.resonance.app

import android.app.Application
import com.darkshadow.resonance.audio.AudioHost
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.platform.PlatformServices

/**
 * AppShell: Cold-start hydrates cached SQLite snapshot synchronously before first Compose frame.
 * Delta sync, token checks, and continuity WebSocket are deferred off startup.
 */
class ResonanceApplication : Application() {
    lateinit var coreClient: CoreClient
        private set
    lateinit var audioHost: AudioHost
        private set
    lateinit var platformServices: PlatformServices
        private set

    override fun onCreate() {
        super.onCreate()
        coreClient = CoreClient(applicationContext)
        audioHost = AudioHost(applicationContext, coreClient)
        platformServices = PlatformServices(applicationContext)

        coreClient.bootstrap()
        audioHost.startObservingRoutes()
        platformServices.startNetworkMonitor()
    }

    override fun onTerminate() {
        audioHost.shutdown()
        coreClient.close()
        super.onTerminate()
    }
}
