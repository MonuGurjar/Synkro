package dev.voidsynkro.synkro.security

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Hardware-backed AndroidKeyStore AES-256-GCM wrapper for the local Ed25519 identity secret.
 *
 * The 32-byte Ed25519 seed is encrypted with a non-exportable AES-256-GCM key stored in
 * AndroidKeyStore and persisted in `context.filesDir/synkro_identity.enc` as `[12-byte IV][ciphertext+tag]`.
 */
class AndroidKeyStoreManager(private val context: Context) {

    companion object {
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "synkro_identity_wrap_key_v1"
        private const val ENCRYPTED_KEY_FILENAME = "synkro_identity.enc"
        private const val GCM_IV_LEN = 12
        private const val GCM_TAG_BITS = 128
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
    }

    private fun getOrCreateWrapKey(): SecretKey {
        val ks = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
        val existing = ks.getKey(KEY_ALIAS, null) as? SecretKey
        if (existing != null) {
            return existing
        }

        val keyGen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setRandomizedEncryptionRequired(true)
            .build()

        keyGen.init(spec)
        return keyGen.generateKey()
    }

    private fun keyFile(): File = File(context.filesDir, ENCRYPTED_KEY_FILENAME)

    /**
     * Loads and decrypts the 32-byte Ed25519 secret seed, or generates, wraps, and persists a new one.
     */
    @Synchronized
    fun loadOrCreateIdentitySecret(generateSecret: () -> ByteArray): ByteArray {
        val file = keyFile()
        val wrapKey = getOrCreateWrapKey()

        if (file.exists()) {
            val payload = file.readBytes()
            if (payload.size > GCM_IV_LEN) {
                val iv = payload.copyOfRange(0, GCM_IV_LEN)
                val cipherBytes = payload.copyOfRange(GCM_IV_LEN, payload.size)
                val cipher = Cipher.getInstance(TRANSFORMATION)
                cipher.init(Cipher.DECRYPT_MODE, wrapKey, GCMParameterSpec(GCM_TAG_BITS, iv))
                return cipher.doFinal(cipherBytes)
            }
        }

        val rawSecret = generateSecret()
        require(rawSecret.size == 32) { "Ed25519 secret must be exactly 32 bytes" }

        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, wrapKey)
        val iv = cipher.iv
        require(iv.size == GCM_IV_LEN) { "Unexpected GCM IV length: ${iv.size}" }
        val encrypted = cipher.doFinal(rawSecret)

        file.writeBytes(iv + encrypted)
        return rawSecret
    }

    @Synchronized
    fun deleteIdentitySecret() {
        val file = keyFile()
        if (file.exists()) {
            file.delete()
        }
    }
}
