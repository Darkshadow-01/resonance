package com.darkshadow.resonance.platform

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONObject
import uniffi.resonance.ServerCredentials
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Server URL/username/salt/token envelope encrypted with a non-exportable
 * Android Keystore AES-256-GCM key. Preferences only ever hold ciphertext.
 */
class ServerCredentialStore(context: Context) {
    private val prefs = context.applicationContext
        .getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    private val keyStore = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }

    @Synchronized
    fun save(credentials: ServerCredentials) {
        val payload = JSONObject()
            .put("serverId", credentials.serverId)
            .put("serverUrl", credentials.serverUrl)
            .put("username", credentials.username)
            .put("tokenHex", credentials.tokenHex)
            .put("salt", credentials.salt)
            .toString()
            .toByteArray(Charsets.UTF_8)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
        val ciphertext = cipher.doFinal(payload)
        val blob = Base64.encodeToString(cipher.iv, Base64.NO_WRAP) +
            ":" +
            Base64.encodeToString(ciphertext, Base64.NO_WRAP)
        val committed = prefs.edit().putString(KEY_BLOB, blob).commit()
        if (!committed) {
            throw IllegalStateException("Unable to store server credentials")
        }
    }

    @Synchronized
    fun load(): ServerCredentials? {
        val blob = prefs.getString(KEY_BLOB, null) ?: return null
        return try {
            val parts = blob.split(":", limit = 2)
            if (parts.size != 2) return null
            val iv = Base64.decode(parts[0], Base64.NO_WRAP)
            val ciphertext = Base64.decode(parts[1], Base64.NO_WRAP)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateKey(), GCMParameterSpec(128, iv))
            val json = JSONObject(String(cipher.doFinal(ciphertext), Charsets.UTF_8))
            val credentials = ServerCredentials(
                serverId = json.getString("serverId"),
                serverUrl = json.getString("serverUrl"),
                username = json.getString("username"),
                tokenHex = json.getString("tokenHex"),
                salt = json.getString("salt"),
            )
            if (
                credentials.serverUrl.isBlank() ||
                credentials.username.isBlank() ||
                credentials.tokenHex.isBlank() ||
                credentials.salt.isBlank()
            ) {
                null
            } else {
                credentials
            }
        } catch (_: Exception) {
            null
        }
    }

    @Synchronized
    fun clear() {
        prefs.edit().remove(KEY_BLOB).commit()
    }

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
