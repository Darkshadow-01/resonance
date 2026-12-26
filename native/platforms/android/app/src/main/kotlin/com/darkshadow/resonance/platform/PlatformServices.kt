package com.darkshadow.resonance.platform

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * PlatformServices: Android Keystore (AES-GCM envelope vault), metered-network
 * awareness, and WorkManager scheduling for background `.part` downloads & outbox flushes.
 */
class PlatformServices(private val context: Context) {
    private val connectivity = context.getSystemService(ConnectivityManager::class.java)

    private val _isMetered = MutableStateFlow(false)
    val isMetered: StateFlow<Boolean> = _isMetered.asStateFlow()

    fun startNetworkMonitor(onNetworkAvailable: () -> Unit = {}) {
        connectivity?.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                onNetworkAvailable()
            }

            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                _isMetered.value = !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                if (caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)) {
                    onNetworkAvailable()
                }
            }
        })
    }

    // Server tokens are sealed by ServerCredentialStore with an Android Keystore AES-256-GCM key.
}
