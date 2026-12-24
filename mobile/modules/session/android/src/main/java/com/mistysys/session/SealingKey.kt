package com.mistysys.session

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * The key that the engine seals this phone's sign-ins with. It is kept sealed itself, by a key that never leaves
 * Android's key store, so the files alone are of no use to anyone.
 */
internal class SealingKey(context: Context) {
  private val file = File(folderOf(context), "sealing.key")

  /** `fresh` is true when there was none: the app was just installed, or its key store was emptied. */
  class Opened(val key: String, val fresh: Boolean)

  fun open(): Opened {
    if (file.exists()) {
      try {
        return Opened(Base64.encodeToString(unsealed(file.readBytes()), Base64.NO_WRAP), false)
      } catch (_: AEADBadTagException) {
        // Its key is gone from Android's key store for good, and with it everything it sealed. Other failures can pass, so those are thrown.
      } catch (_: KeyPermanentlyInvalidatedException) {
      }
    }
    val made = ByteArray(32).also(SecureRandom()::nextBytes)
    val part = File(file.path + ".part")
    part.writeBytes(sealed(made))
    check(part.renameTo(file)) { "This phone couldn't keep its sign-in key." }
    return Opened(Base64.encodeToString(made, Base64.NO_WRAP), true)
  }

  private fun master(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    (store.getKey(NAME, null) as? SecretKey)?.let { return it }
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
      init(
        KeyGenParameterSpec.Builder(NAME, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
          .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
          .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
          .setKeySize(256)
          .build(),
      )
      generateKey()
    }
  }

  private fun sealed(plain: ByteArray) = Cipher.getInstance(CIPHER).run {
    init(Cipher.ENCRYPT_MODE, master())
    iv + doFinal(plain)
  }

  private fun unsealed(kept: ByteArray) = Cipher.getInstance(CIPHER).run {
    init(Cipher.DECRYPT_MODE, master(), GCMParameterSpec(128, kept, 0, 12))
    doFinal(kept, 12, kept.size - 12)
  }

  companion object {
    private const val NAME = "misty-session"
    private const val CIPHER = "AES/GCM/NoPadding"

    /** Private to Misty, and left out of every backup. */
    fun folderOf(context: Context) = File(context.noBackupFilesDir, "misty-session").apply { mkdirs() }
  }
}
