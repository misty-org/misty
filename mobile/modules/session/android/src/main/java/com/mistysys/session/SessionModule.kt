package com.mistysys.session

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.ImageDecoder
import android.graphics.Paint
import android.graphics.Rect
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.functions.Coroutine
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File

/** Passes requests to the sign-in engine in `modules/session/engine/crate`, and asks Android for the few things only an app can. */
class SessionModule : Module() {
  private val context: Context get() = requireNotNull(appContext.reactContext).applicationContext
  private val presence by lazy { Presence(context) }
  private var page: Promise? = null
  private var confirming: CompletableDeferred<Boolean>? = null

  override fun definition() = ModuleDefinition {
    Name("MistySession")

    AsyncFunction("start") { ask: String, promise: Promise ->
      try {
        setUp(context)
      } catch (_: Exception) {
        // Its key can't be read right now. Nothing is made up in its place.
        return@AsyncFunction promise.resolve("""{"error":"locked","detail":""}""")
      }
      Engine.ask(ask, promise::resolve)
    }

    Function("stop") { id: String -> Engine.stop(id) }

    AsyncFunction("authenticateUserPresence") Coroutine { reason: String ->
      withContext(Dispatchers.Main) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) presence.ask(activity(), reason) else confirm(reason)
      }
      true
    }

    /** The device's ID is the engine's to know, so it isn't named here. */
    AsyncFunction("devicePresenceKey") { server: String ->
      presence.publicKey(server).let { mapOf("deviceId" to "", "jkt" to it.thumbprint, "jwk" to it.jwk) }
    }

    AsyncFunction("signRecordWithPresence") Coroutine { server: String, domain: String, payload: String, version: Int, reason: String ->
      val signed = withContext(Dispatchers.Main) { presence.sign(activity(), server, domain.trim(), payload, version, reason, ::confirm) }
      mapOf("signature" to signed.token, "signerDeviceId" to "", "signerJkt" to signed.thumbprint, "issuedAt" to signed.issuedAt)
    }

    /** Writes the middle of a picture as a PNG of this size. */
    AsyncFunction("cropPicture") { from: String, to: String, width: Int, height: Int ->
      val picture = runCatching { pictureAt(File(from), maxOf(width, height)) }.getOrNull() ?: throw UnreadablePicture()
      // As much of it as has the shape that is asked for.
      val scale = minOf(picture.width.toDouble() / width, picture.height.toDouble() / height)
      val (across, down) = (width * scale).toInt() to (height * scale).toInt()
      val (left, top) = (picture.width - across) / 2 to (picture.height - down) / 2
      val cut = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
      Canvas(cut).drawBitmap(picture, Rect(left, top, left + across, top + down), Rect(0, 0, width, height), Paint(Paint.FILTER_BITMAP_FLAG))
      val part = File("$to.part")
      part.outputStream().use { cut.compress(Bitmap.CompressFormat.PNG, 100, it) }
      if (!part.renameTo(File(to))) throw UnreadablePicture()
    }

    /** Shows a service's own page over the app, in the person's browser. Misty can't read what is typed there. */
    AsyncFunction("openPage") { address: String, promise: Promise ->
      val url = Uri.parse(address)
      if (url.scheme != "https") throw UnopenedPage()
      ended()
      try {
        // With this a browser shows only the page, over Misty. One that can't opens it as usual.
        activity().startActivity(
          Intent(Intent.ACTION_VIEW, url).putExtras(Bundle().apply { putBinder("android.support.customtabs.extra.SESSION", null) }),
        )
      } catch (_: android.content.ActivityNotFoundException) {
        throw UnopenedPage()
      }
      page = promise
    }.runOnQueue(Queues.MAIN)

    Function("closePage") {
      appContext.currentActivity?.let { shown ->
        shown.runOnUiThread {
          // Whatever lies over Misty goes away with this.
          if (page != null) shown.startActivity(Intent(shown, shown.javaClass).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP))
          ended()
        }
      }
      Unit
    }

    // Misty is in front again, so the page is closed.
    OnActivityEntersForeground { ended() }
    OnActivityResult { _, result ->
      if (result.requestCode == CONFIRM) {
        confirming?.complete(result.resultCode == Activity.RESULT_OK)
        confirming = null
      }
    }
  }

  private fun activity() = appContext.currentActivity ?: throw UnopenedPage()

  private fun ended() {
    page?.resolve(null)
    page = null
  }

  /** The screen lock's own question, for phones older than Android 11. */
  private suspend fun confirm(reason: String) {
    val answer = CompletableDeferred<Boolean>()
    confirming?.complete(false)
    confirming = answer
    activity().startActivityForResult(presence.older(reason), CONFIRM)
    if (!answer.await()) throw NotConfirmed("Authentication was canceled.")
  }

  private fun pictureAt(file: File, side: Int): Bitmap? {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      return ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { decoder, info, _ ->
        decoder.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        decoder.setTargetSampleSize((minOf(info.size.width, info.size.height) / side).coerceAtLeast(1))
      }
    }
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeFile(file.path, size)
    return BitmapFactory.decodeFile(file.path, BitmapFactory.Options().apply { inSampleSize = (minOf(size.outWidth, size.outHeight) / side).coerceAtLeast(1) })
  }

  private companion object {
    const val CONFIRM = 7301
    var ready = false

    @Synchronized
    fun setUp(context: Context) {
      if (ready) return
      val opened = SealingKey(context).open()
      val version = context.packageManager.getPackageInfo(context.packageName, 0).versionName
      val name = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N_MR1) Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME) else null
      Engine.trust(context)
      Engine.setUp(
        JSONObject()
          .put("version", version.orEmpty())
          .put("name", name ?: Build.MODEL)
          .put("fresh", opened.fresh)
          .put("storageDir", SealingKey.folderOf(context).path)
          .put("masterKeyBase64", opened.key)
          .toString(),
      )
      ready = true
    }
  }
}

private class UnreadablePicture : CodedException("This picture couldn't be read. Choose another one.")

private class UnopenedPage : CodedException("The page couldn't be opened. Try again.")
