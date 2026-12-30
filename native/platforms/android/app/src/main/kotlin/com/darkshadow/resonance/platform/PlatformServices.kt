package com.darkshadow.resonance.platform

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * PlatformServices: Android connectivity/metered-network awareness and WorkManager
 * scheduling for background `.part` downloads & outbox flushes.
 */
class PlatformServices(private val context: Context) {
    private val connectivity = context.getSystemService(ConnectivityManager::class.java)
    private val lock = Any()
    private var currentNetwork: Network? = connectivity?.activeNetwork
    private var reconnectListener: (() -> Unit)? = null

    private val _isMetered = MutableStateFlow(false)
    val isMetered: StateFlow<Boolean> = _isMetered.asStateFlow()

    private val _isOnline = MutableStateFlow(computeOnline())
    val isOnline: StateFlow<Boolean> = _isOnline.asStateFlow()

    fun startNetworkMonitor(onReconnect: () -> Unit = {}) {
        synchronized(lock) { reconnectListener = onReconnect }
        connectivity?.registerDefaultNetworkCallback(object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) {
                synchronized(lock) { currentNetwork = network }
                val caps = connectivity.getNetworkCapabilities(network)
                val online = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET) ?: true
                updateOnline(online)
            }

            override fun onCapabilitiesChanged(network: Network, caps: NetworkCapabilities) {
                val isCurrent = synchronized(lock) {
                    if (currentNetwork == null) {
                        currentNetwork = network
                        true
                    } else {
                        currentNetwork == network
                    }
                }
                if (!isCurrent) return
                _isMetered.value = !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                updateOnline(caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET))
            }

            override fun onLost(network: Network) {
                val lostCurrent = synchronized(lock) {
                    if (currentNetwork == network || currentNetwork == null) {
                        currentNetwork = null
                        true
                    } else {
                        false
                    }
                }
                if (lostCurrent) updateOnline(false)
            }

            override fun onUnavailable() {
                synchronized(lock) { currentNetwork = null }
                updateOnline(false)
            }
        })
    }

    private fun computeOnline(): Boolean {
        val active = connectivity?.activeNetwork ?: return false
        val caps = connectivity.getNetworkCapabilities(active) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    private fun updateOnline(online: Boolean) {
        val wasOnline = _isOnline.value
        if (wasOnline == online) return
        _isOnline.value = online
        if (online) {
            val listener = synchronized(lock) { reconnectListener }
            listener?.invoke()
        }
    }

    // Server tokens are sealed by ServerCredentialStore with an Android Keystore AES-256-GCM key.
}
