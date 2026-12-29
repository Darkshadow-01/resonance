package com.darkshadow.resonance.app

import android.app.Application
import com.darkshadow.resonance.audio.AudioHost
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.platform.CoverArtLoader
import com.darkshadow.resonance.platform.PlatformServices
import com.darkshadow.resonance.platform.ServerCredentialStore
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicBoolean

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
    lateinit var credentialStore: ServerCredentialStore
        private set

    private val outboxScope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val outboxFlushInFlight = AtomicBoolean(false)

    override fun onCreate() {
        super.onCreate()
        CoverArtLoader.install(this)
        coreClient = CoreClient(applicationContext)
        audioHost = AudioHost(applicationContext, coreClient)
        platformServices = PlatformServices(applicationContext)
        credentialStore = ServerCredentialStore(applicationContext)

        coreClient.bootstrap()
        try {
            val stored = credentialStore.load()
            if (stored != null) {
                coreClient.restoreServer(stored)
            }
            coreClient.reportCredentialError(null)
        } catch (_: Exception) {
            coreClient.reportCredentialError(
                "Saved server credentials could not be restored. Sign in to the server again.",
            )
        }
        audioHost.startObservingRoutes()
        platformServices.startNetworkMonitor(onNetworkAvailable = { requestOutboxFlush() })
    }

    /** Called on connectivity regain and app foregrounding to drain the durable mutation outbox. */
    fun requestOutboxFlush() {
        val snapshot = coreClient.library.value ?: return
        val serverId = snapshot.activeServerId ?: return
        if (snapshot.outboxPending == 0UL) return
        if (!outboxFlushInFlight.compareAndSet(false, true)) return
        outboxScope.launch {
            try {
                runCatching { coreClient.flushOutbox(serverId) }
            } finally {
                outboxFlushInFlight.set(false)
            }
        }
    }
}
