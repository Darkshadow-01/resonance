package com.darkshadow.resonance.platform

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import uniffi.resonance.ServerCredentials
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Server URL/username/salt/token envelopes encrypted with a non-exportable
 * Android Keystore AES-256-GCM key. Preferences only ever hold ciphertext.
 */
class ServerCredentialStore(context: Context) {
    private val prefs = context.applicationContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    // Loading AndroidKeyStore costs tens of ms on the emulator; skip it entirely when no vault blob exists.
    private val keyStore by lazy { KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) } }

    @Synchronized
    fun save(credentials: ServerCredentials) {
        val existing = try {
            decodeStored()
        } catch (error: Exception) {
            throw IllegalStateException("Stored server credentials are unreadable", error)
        }
        val entries = JSONArray()
        entries.put(credentials.toJson())
        existing
            .filterNot { it.serverId == credentials.serverId }
            .forEach { entries.put(it.toJson()) }
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        val ciphertext = cipher.doFinal(entries.toString().toByteArray(Charsets.UTF_8))
        val blob = Base64.encodeToString(cipher.iv, Base64.NO_WRAP) +
            ":" +
            Base64.encodeToString(ciphertext, Base64.NO_WRAP)
        val committed = prefs.edit().putString(KEY_BLOB, blob).commit()
        if (!committed) {
            throw IllegalStateException("Unable to store server credentials")
        }
    }

    /**
     * Returns the most recently active credentials, or null only when none are
     * stored. Corrupt, malformed, or unreadable ciphertext throws so the shell
     * surfaces a restore failure instead of silently presenting a signed-out state.
     */
    @Synchronized
    fun load(): ServerCredentials? = decodeStored().firstOrNull()

    @Synchronized
    fun list(): List<ServerCredentials> = decodeStored()

    private fun decodeStored(): List<ServerCredentials> {
        val blob = prefs.getString(KEY_BLOB, null) ?: return emptyList()
        try {
            val parts = blob.split(":", limit = 2)
            check(parts.size == 2 && parts[0].isNotBlank() && parts[1].isNotBlank()) {
                "malformed credential envelope"
            }
            val iv = Base64.decode(parts[0], Base64.NO_WRAP)
            val ciphertext = Base64.decode(parts[1], Base64.NO_WRAP)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateKey(), GCMParameterSpec(128, iv))
            val raw = String(cipher.doFinal(ciphertext), Charsets.UTF_8)
            val entries = if (raw.trimStart().startsWith("[")) {
                val array = JSONArray(raw)
                List(array.length()) { index -> array.getJSONObject(index).toCredentials() }
            } else {
                listOf(JSONObject(raw).toCredentials())
            }
            entries.forEach { credentials ->
                check(
                    credentials.serverId.isNotBlank() &&
                        credentials.serverUrl.isNotBlank() &&
                        credentials.username.isNotBlank() &&
                        credentials.tokenHex.isNotBlank() &&
                        credentials.salt.isNotBlank(),
                ) { "incomplete stored credentials" }
            }
            return entries
        } catch (error: Exception) {
            throw IllegalStateException("Stored server credentials are unreadable", error)
        }
    }

    @Synchronized
    fun clear() {
        val committed = prefs.edit().remove(KEY_BLOB).commit()
        check(committed) { "Unable to clear stored server credentials" }
    }

    private fun ServerCredentials.toJson(): JSONObject = JSONObject()
        .put("serverId", serverId)
        .put("serverUrl", serverUrl)
        .put("username", username)
        .put("tokenHex", tokenHex)
        .put("salt", salt)

    private fun JSONObject.toCredentials(): ServerCredentials = ServerCredentials(
        serverId = getString("serverId"),
        serverUrl = getString("serverUrl"),
        username = getString("username"),
        tokenHex = getString("tokenHex"),
        salt = getString("salt"),
    )

    private fun getOrCreateKey(): SecretKey {
        val existing = keyStore.getEntry(KEY_ALIAS, null) as? KeyStore.SecretKeyEntry
        if (existing != null) return existing.secretKey
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    companion object {
        internal const val PREFS_NAME = "resonance_server_vault"
        internal const val KEY_BLOB = "server_credentials_blob"
        private const val KEY_ALIAS = "resonance.server.vault.v1"
        private const val ANDROID_KEYSTORE = "AndroidKeyStore"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
    }
}
