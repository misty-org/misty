package com.mistysys.notices

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.math.BigInteger
import java.nio.ByteBuffer
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.SecureRandom
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import java.security.spec.PKCS8EncodedKeySpec
import javax.crypto.Cipher
import javax.crypto.KeyAgreement
import javax.crypto.KeyGenerator
import javax.crypto.Mac
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.crypto.spec.SecretKeySpec

private const val URL = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP

internal fun ByteArray.text(): String = Base64.encodeToString(this, URL)
internal fun String.bytes(): ByteArray = Base64.decode(this, URL)

/** What a server needs to write to this phone, so that Google passes on what it can't read (RFC 8291). */
internal class NoticeKeys(private val public: ByteArray, private val private: ByteArray, val auth: ByteArray, val serverKey: String) {
  val p256dh get() = public.text()

  fun open(message: ByteArray): ByteArray {
    val from = ByteBuffer.wrap(message)
    val salt = ByteArray(16).also(from::get)
    require(from.int >= message.size - 86) { "More than one record" }
    val sender = ByteArray(from.get().toInt() and 0xff).also(from::get)
    val sealed = ByteArray(from.remaining()).also(from::get)
    val factory = KeyFactory.getInstance("EC")
    val mine = factory.generatePrivate(PKCS8EncodedKeySpec(private))
    val curve = (factory.generatePublic(java.security.spec.X509EncodedKeySpec(P256 + public)) as ECPublicKey).params
    require(sender.size == 65 && sender[0] == 4.toByte()) { "Not a key" }
    val point = ECPoint(BigInteger(1, sender.copyOfRange(1, 33)), BigInteger(1, sender.copyOfRange(33, 65)))
    val shared = KeyAgreement.getInstance("ECDH").run {
      init(mine)
      doPhase(factory.generatePublic(ECPublicKeySpec(point, curve)), true)
      generateSecret()
    }
    val secret = derived(auth, shared, "WebPush: info\u0000".encodeToByteArray() + public + sender, 32)
    val key = derived(salt, secret, "Content-Encoding: aes128gcm\u0000".encodeToByteArray(), 16)
    val nonce = derived(salt, secret, "Content-Encoding: nonce\u0000".encodeToByteArray(), 12)
    val plain = Cipher.getInstance("AES/GCM/NoPadding").run {
      init(Cipher.DECRYPT_MODE, SecretKeySpec(key, "AES"), GCMParameterSpec(128, nonce))
      doFinal(sealed)
    }
    // The text ends at a 2, with zeros after it as padding.
    val end = plain.indexOfLast { it != 0.toByte() }
    require(end >= 0 && plain[end] == 2.toByte()) { "Not a whole message" }
    return plain.copyOf(end)
  }

  companion object {
    /** Everything of a P-256 key in its usual form that comes before the point. */
    private val P256 = "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgA".let { Base64.decode("$it=", Base64.NO_WRAP) }
    private const val SEALING = "misty-notices"

    /**
     * The channel and keys kept for one server. A new channel gets a name that was never used: Google takes nothing more
     * for one this phone has forgotten, so signing in again has to start another.
     */
    fun forServer(context: Context, serverKey: String): Pair<String, NoticeKeys> =
      all(context).firstOrNull { (_, keys) -> keys.serverKey == serverKey } ?: create(context, serverKey)

    fun of(context: Context, channel: String): NoticeKeys? {
      val kept = kept(context).getString(channel, null) ?: return null
      return runCatching {
        val (public, private, auth, serverKey) = unsealed(kept.bytes()).decodeToString().split(' ')
        NoticeKeys(public.bytes(), private.bytes(), auth.bytes(), serverKey)
      }.getOrNull()
    }

    private fun create(context: Context, serverKey: String): Pair<String, NoticeKeys> {
      val pair = KeyPairGenerator.getInstance("EC").run {
        initialize(ECGenParameterSpec("secp256r1"))
        generateKeyPair()
      }
      val public = pair.public.encoded.takeLast(65).toByteArray()
      val auth = ByteArray(16).also(SecureRandom()::nextBytes)
      val made = NoticeKeys(public, pair.private.encoded, auth, serverKey)
      val text = listOf(public.text(), pair.private.encoded.text(), auth.text(), serverKey).joinToString(" ")
      val channel = ByteArray(12).also(SecureRandom()::nextBytes).text()
      kept(context).edit().putString(channel, sealed(text.encodeToByteArray()).text()).apply()
      return channel to made
    }

    fun all(context: Context) = kept(context).all.keys.mapNotNull { channel -> of(context, channel)?.let { channel to it } }

    fun forgetAll(context: Context) = kept(context).edit().clear().apply()

    private fun kept(context: Context) = context.getSharedPreferences("misty.notice-keys", Context.MODE_PRIVATE)

    private fun derived(salt: ByteArray, from: ByteArray, about: ByteArray, size: Int): ByteArray {
      fun mac(key: ByteArray, text: ByteArray) = Mac.getInstance("HmacSHA256").run {
        init(SecretKeySpec(key, "HmacSHA256"))
        doFinal(text)
      }
      return mac(mac(salt, from), about + 1.toByte()).copyOf(size)
    }

    /** Never leaves the phone's own key store. */
    private fun sealing(): SecretKey {
      val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
      (store.getKey(SEALING, null) as? SecretKey)?.let { return it }
      return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
        init(
          KeyGenParameterSpec.Builder(SEALING, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build(),
        )
        generateKey()
      }
    }

    private fun sealed(text: ByteArray) = Cipher.getInstance("AES/GCM/NoPadding").run {
      init(Cipher.ENCRYPT_MODE, sealing())
      iv + doFinal(text)
    }

    private fun unsealed(kept: ByteArray) = Cipher.getInstance("AES/GCM/NoPadding").run {
      init(Cipher.DECRYPT_MODE, sealing(), GCMParameterSpec(128, kept, 0, 12))
      doFinal(kept, 12, kept.size - 12)
    }
  }
}
