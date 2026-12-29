package com.darkshadow.resonance.platform

import android.content.Context

/**
 * Durable per-server login lockout: 3 failed attempts, then exponential
 * backoff 30s, 60s, ... capped at 15 minutes. Persists across process restarts.
 */
class LoginLockoutStore(context: Context) {
    private val prefs = context.applicationContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun remainingLockoutMs(serverUrl: String, nowMs: Long = System.currentTimeMillis()): Long {
        val until = prefs.getLong(lockoutKey(serverUrl), 0L)
        return (until - nowMs).coerceAtLeast(0L)
    }

    fun recordFailure(serverUrl: String, nowMs: Long = System.currentTimeMillis()): Long {
        val attemptsKey = attemptsKey(serverUrl)
        val attempts = prefs.getInt(attemptsKey, 0) + 1
        val lockoutMs = if (attempts >= FREE_ATTEMPTS) {
            val exponent = (attempts - FREE_ATTEMPTS).coerceAtMost(20)
            val base = BASE_BACKOFF_MS shl exponent
            base.coerceAtMost(MAX_BACKOFF_MS)
        } else {
            0L
        }
        prefs.edit()
            .putInt(attemptsKey, attempts)
            .putLong(lockoutKey(serverUrl), if (lockoutMs > 0L) nowMs + lockoutMs else 0L)
            .commit()
        return lockoutMs
    }

    fun clear(serverUrl: String) {
        prefs.edit()
            .remove(attemptsKey(serverUrl))
            .remove(lockoutKey(serverUrl))
            .commit()
    }

    fun clearAll() {
        prefs.edit().clear().commit()
    }

    private fun serverKey(serverUrl: String): String {
        val normalized = serverUrl.trim().trimEnd('/').lowercase()
        return normalized.replace(Regex("[^a-z0-9._:-]"), "_")
    }

    private fun attemptsKey(serverUrl: String) = "attempts_${serverKey(serverUrl)}"

    private fun lockoutKey(serverUrl: String) = "until_${serverKey(serverUrl)}"

    companion object {
        const val FREE_ATTEMPTS = 3
        const val BASE_BACKOFF_MS = 30_000L
        const val MAX_BACKOFF_MS = 15 * 60_000L
        private const val PREFS_NAME = "resonance_login_lockout"
    }
}
