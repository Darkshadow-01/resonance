package com.darkshadow.resonance.vault

import android.app.Activity
import android.content.Context
import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.nio.charset.StandardCharsets
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

@InvokeArg
internal class KeyArgs {
    lateinit var key: String
}

@InvokeArg
internal class SetItemArgs {
    lateinit var key: String
    lateinit var value: String
}

/**
 * Hardware-backed Android Keystore credential vault for Resonance (Ticket 49).
 *
 * Uses an AES-256-GCM master key held inside `AndroidKeyStore` (`KeyGenParameterSpec`)
 * to seal and unseal individual values persisted as `base64(iv12 || ciphertext+tag)`
 * inside `MODE_PRIVATE` SharedPreferences. Never falls back to plaintext storage.
 */
@TauriPlugin
class AndroidVaultPlugin(private val activity: Activity) : Plugin(activity) {
    private val prefs: SharedPreferences by lazy {
        activity.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    }

    @Command
    fun isAvailable(invoke: Invoke) {
        val result = JSObject()
        val ok = try {
            getOrCreateMasterKey()
            true
        } catch (_: Exception) {
            false
        }
        result.put("available", ok)
        invoke.resolve(result)
    }

    @Command
    fun getItem(invoke: Invoke) {
        val args = invoke.parseArgs(KeyArgs::class.java)
        val key = args.key.trim()
        if (key.isEmpty()) {
            invoke.reject("Vault key must not be empty")
            return
        }

        val sealed = prefs.getString(key, null)
        if (sealed == null) {
            val result = JSObject()
            result.put("value", null as String?)
            invoke.resolve(result)
            return
        }

        try {
            val plaintext = unseal(sealed)
            val result = JSObject()
            result.put("value", plaintext)
            invoke.resolve(result)
        } catch (_: Exception) {
            // Fail closed: do not leak underlying cipher or key state.
            invoke.reject("Android Keystore could not decrypt the stored entry")
        }
    }

    @Command
    fun setItem(invoke: Invoke) {
        val args = invoke.parseArgs(SetItemArgs::class.java)
        val key = args.key.trim()
        if (key.isEmpty()) {
            invoke.reject("Vault key must not be empty")
            return
        }

        try {
            val sealed = seal(args.value)
            val committed = prefs.edit().putString(key, sealed).commit()
            if (!committed) {
                invoke.reject("Android vault could not persist encrypted entry")
                return
            }
            invoke.resolve()
        } catch (_: Exception) {
            invoke.reject("Android Keystore could not encrypt the credential entry")
        }
    }

    @Command
    fun removeItem(invoke: Invoke) {
        val args = invoke.parseArgs(KeyArgs::class.java)
        val key = args.key.trim()
        if (key.isEmpty()) {
            invoke.reject("Vault key must not be empty")
            return
        }

        val committed = prefs.edit().remove(key).commit()
        if (!committed) {
            invoke.reject("Android vault could not remove stored entry")
            return
        }
        invoke.resolve()
    }

    private fun getOrCreateMasterKey(): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER)
        keyStore.load(null)
        val existing = keyStore.getKey(KEY_ALIAS, null)
        if (existing is SecretKey) {
            return existing
        }

        val keyGenerator = KeyGenerator.getInstance(
            KeyProperties.KEY_ALGORITHM_AES,
            KEYSTORE_PROVIDER
        )
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setRandomizedEncryptionRequired(true)
            .build()
        keyGenerator.init(spec)
        return keyGenerator.generateKey()
    }

    private fun seal(plaintext: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateMasterKey())
        val iv = cipher.iv
        require(iv.size == GCM_IV_BYTES) { "Unexpected GCM IV length" }
        val ciphertext = cipher.doFinal(plaintext.toByteArray(StandardCharsets.UTF_8))
        val combined = ByteArray(iv.size + ciphertext.size)
        System.arraycopy(iv, 0, combined, 0, iv.size)
        System.arraycopy(ciphertext, 0, combined, iv.size, ciphertext.size)
        return Base64.encodeToString(combined, Base64.NO_WRAP)
    }

    private fun unseal(encoded: String): String {
        val combined = Base64.decode(encoded, Base64.NO_WRAP)
        require(combined.size > GCM_IV_BYTES) { "Malformed vault payload" }
        val iv = combined.copyOfRange(0, GCM_IV_BYTES)
        val ciphertext = combined.copyOfRange(GCM_IV_BYTES, combined.size)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(
            Cipher.DECRYPT_MODE,
            getOrCreateMasterKey(),
            GCMParameterSpec(GCM_TAG_BITS, iv)
        )
        val plaintextBytes = cipher.doFinal(ciphertext)
        return String(plaintextBytes, StandardCharsets.UTF_8)
    }

    companion object {
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "resonance_vault_master_v1"
        private const val PREFS_NAME = "resonance_android_vault"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val GCM_IV_BYTES = 12
        private const val GCM_TAG_BITS = 128
    }
}
