package dev.radaiko.gourmetclient.cmp.core

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import uniffi.snackpilot_cmp_bridge.HostCredentials
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The host's credential slots (REQ-PLT-01), backed by an AES-GCM key that never leaves the
 * Android Keystore. Only ciphertext (iv || tag || crypt) reaches SharedPreferences, so a backup
 * or a rooted-file dump exposes no credential and the key is non-exportable.
 *
 * Same four slot names as the shipping app: `gourmet_username`, `gourmet_password`,
 * `ventopay_username`, `ventopay_password`.
 */
class AndroidCredentialStore(context: Context) : HostCredentials {
    private val prefs =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun key(): SecretKey {
        val ks = KeyStore.getInstance(ANDROID_KEYSTORE).apply { load(null) }
        (ks.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }
        val gen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, ANDROID_KEYSTORE)
        gen.init(
            KeyGenParameterSpec.Builder(
                ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return gen.generateKey()
    }

    override fun getCredential(key: String): String? {
        val blob = prefs.getString(key, null) ?: return null
        val bytes = Base64.decode(blob, Base64.NO_WRAP)
        if (bytes.size <= IV_BYTES) return null
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(
            Cipher.DECRYPT_MODE,
            key(),
            GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES),
        )
        val plain = cipher.doFinal(bytes, IV_BYTES, bytes.size - IV_BYTES)
        return String(plain, Charsets.UTF_8)
    }

    override fun saveCredential(key: String, value: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val iv = cipher.iv
        val crypt = cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        val blob = Base64.encodeToString(iv + crypt, Base64.NO_WRAP)
        prefs.edit().putString(key, blob).commit()
    }

    override fun clearCredential(key: String) {
        prefs.edit().remove(key).commit()
    }

    private companion object {
        const val PREFS = "snackpilot_cmp_credentials"
        const val ANDROID_KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "snackpilot_cmp_credentials_key"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
        const val TAG_BITS = 128
    }
}
