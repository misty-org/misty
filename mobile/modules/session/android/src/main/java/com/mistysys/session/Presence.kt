package com.mistysys.session

import android.app.Activity
import android.app.KeyguardManager
import android.content.Context
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import expo.modules.kotlin.exception.CodedException
import org.json.JSONObject
import java.math.BigInteger
import java.net.URI
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec

internal class NotConfirmed(said: String) : CodedException(said)

/**
 * The keys that say a person was there: one for each server, made in the phone's own key store and only usable right
 * after a fingerprint, a face or the screen lock. See `crates/session/signed_record.rs` for what they sign.
 */
internal class Presence(private val context: Context) {
  private val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }

  class Public(val jwk: Map<String, String>, val thumbprint: String)

  private fun aliasOf(server: String) = "misty-presence\n${originOf(server)}"

  private fun originOf(server: String): String {
    val address = runCatching { URI(server) }.getOrNull()
    val (scheme, host) = address?.scheme?.lowercase() to address?.host?.lowercase()
    if (scheme == null || host.isNullOrEmpty()) throw NotConfirmed("That server's address can't be read.")
    return if (address!!.port > 0) "$scheme://$host:${address.port}" else "$scheme://$host"
  }

  private fun secured() {
    if (context.getSystemService(KeyguardManager::class.java)?.isDeviceSecure != true)
      throw NotConfirmed("This needs a screen lock. Set one in this phone's settings, then try again.")
  }

  private fun create(alias: String) {
    secured()
    val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_SIGN)
      .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
      .setDigests(KeyProperties.DIGEST_SHA256)
      .setUserAuthenticationRequired(true)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      // Zero seconds: every signature is confirmed by itself.
      spec.setUserAuthenticationParameters(0, KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL)
    } else {
      // Older phones can't tie the screen lock to one signature, so it counts for a moment.
      @Suppress("DEPRECATION")
      spec.setUserAuthenticationValidityDurationSeconds(MOMENT)
    }
    KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore").run {
      initialize(spec.build())
      generateKeyPair()
    }
  }

  fun publicKey(server: String): Public {
    val alias = aliasOf(server)
    if (!store.containsAlias(alias)) create(alias)
    val point = (store.getCertificate(alias).publicKey as ECPublicKey).w
    val (x, y) = part(point.affineX).url() to part(point.affineY).url()
    val canonical = """{"crv":"P-256","kty":"EC","x":"$x","y":"$y"}"""
    return Public(mapOf("kty" to "EC", "crv" to "P-256", "x" to x, "y" to y), sha256(canonical.encodeToByteArray()).url())
  }

  class Signed(val token: String, val thumbprint: String, val issuedAt: Long)

  /** Signs a record once the person confirmed it. `confirm` shows the question of a phone that is older than Android 11. */
  suspend fun sign(activity: Activity, server: String, domain: String, payload: String, version: Int, reason: String, confirm: suspend (String) -> Unit): Signed {
    val public = publicKey(server)
    val issuedAt = System.currentTimeMillis() / 1000
    val header = """{"alg":"ES256","jwk":{"crv":"P-256","kty":"EC","x":"${public.jwk["x"]}","y":"${public.jwk["y"]}"},"typ":"misty-record+jwt"}"""
    val claims = buildString {
      append("""{"dom":${JSONObject.quote(domain)},"iat":$issuedAt,"psh":"${sha256(payload.encodeToByteArray()).url()}"""")
      if (version > 0) append(""","ver":$version""")
      append("}")
    }
    val text = "${header.encodeToByteArray().url()}.${claims.encodeToByteArray().url()}"
    val key = store.getKey(aliasOf(server), null) as? PrivateKey ?: throw NotConfirmed("This phone's signing key is gone.")
    val signature = Signature.getInstance("SHA256withECDSA")
    val ready = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
      signature.initSign(key)
      ask(activity, reason, BiometricPrompt.CryptoObject(signature))!!.signature!!
    } else {
      confirm(reason)
      signature.apply { initSign(key) }
    }
    ready.update(text.encodeToByteArray())
    return Signed("$text.${raw(ready.sign()).url()}", public.thumbprint, issuedAt)
  }

  /** Asks for a fingerprint, a face or the screen lock, on Android 11 and later. */
  suspend fun ask(activity: Activity, reason: String, about: BiometricPrompt.CryptoObject? = null): BiometricPrompt.CryptoObject? {
    secured()
    return kotlinx.coroutines.suspendCancellableCoroutine { waiting ->
      val stop = CancellationSignal()
      waiting.invokeOnCancellation { stop.cancel() }
      val prompt = BiometricPrompt.Builder(activity)
        .setTitle("Confirm it's you")
        .setDescription(reason)
        .setAllowedAuthenticators(Authenticators.BIOMETRIC_STRONG or Authenticators.DEVICE_CREDENTIAL)
        .build()
      val answers = object : BiometricPrompt.AuthenticationCallback() {
        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
          if (waiting.isActive) waiting.resumeWith(Result.success(result.cryptoObject))
        }

        override fun onAuthenticationError(code: Int, said: CharSequence) {
          val words = if (code == BiometricPrompt.BIOMETRIC_ERROR_USER_CANCELED) "Authentication was canceled." else said.toString()
          if (waiting.isActive) waiting.resumeWith(Result.failure(NotConfirmed(words)))
        }
      }
      if (about == null) prompt.authenticate(stop, activity.mainExecutor, answers) else prompt.authenticate(about, stop, activity.mainExecutor, answers)
    }
  }

  fun older(reason: String) =
    context.getSystemService(KeyguardManager::class.java)?.let {
      secured()
      @Suppress("DEPRECATION")
      it.createConfirmDeviceCredentialIntent("Confirm it's you", reason)
    } ?: throw NotConfirmed("This phone can't confirm that it's you.")

  companion object {
    private const val MOMENT = 10

    private fun ByteArray.url() = Base64.encodeToString(this, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
    private fun sha256(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes)

    /** A number as exactly 32 bytes. */
    private fun part(number: BigInteger): ByteArray {
      val bytes = number.toByteArray().dropWhile { it == 0.toByte() }.toByteArray()
      require(bytes.size <= 32) { "Too long" }
      return ByteArray(32 - bytes.size) + bytes
    }

    /** Java wraps the two numbers of a signature in ASN.1, and a token has them side by side. */
    private fun raw(der: ByteArray): ByteArray {
      require(der.size > 8 && der[0] == 0x30.toByte() && der[1].toInt() == der.size - 2) { "Not a signature" }
      fun numberAt(at: Int) = BigInteger(der.copyOfRange(at + 2, at + 2 + der[at + 1]))
      return part(numberAt(2)) + part(numberAt(4 + der[3]))
    }
  }
}
