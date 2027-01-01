package com.mistysys.office

import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.pdf.PdfRenderer
import android.os.ParcelFileDescriptor
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.asCoroutineDispatcher
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors
import kotlin.math.roundToInt

/** The shared Rust engines, through `engine/jni.c`. */
private object Engine {
  init {
    System.loadLibrary("misty_office")
  }

  external fun call(ask: ByteArray): ByteArray?
}

/**
 * Passes requests to the shared Rust engines, and draws PDF pages with the system's own reader.
 * Nothing is decided here: what a request means is in `desktop/src-tauri/crates/misty-office`.
 */
class OfficeModule : Module() {
  // One thread, so a page is never drawn while an edit is changing it.
  private val thread = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
  private val queue = CoroutineScope(SupervisorJob() + thread)

  override fun definition() = ModuleDefinition {
    Name("MistyOffice")

    AsyncFunction("call") { ask: String ->
      Engine.call(ask.encodeToByteArray())?.decodeToString() ?: """{"error":"The engine didn't answer."}"""
    }.runOnQueue(queue)

    /** Each page's width and height in points, as it is read: a quarter turn makes it wide. */
    AsyncFunction("pdfPages") { path: String ->
      read(path) { pdf -> (0 until pdf.pageCount).map { index -> pdf.openPage(index).use { listOf(it.width.toDouble(), it.height.toDouble()) } } }
    }.runOnQueue(queue)

    AsyncFunction("drawPdfPage") { path: String, index: Int, width: Double, to: String ->
      val picture = read(path) { pdf ->
        pdf.openPage(index).use { page ->
          val height = (width * page.height / page.width.coerceAtLeast(1)).roundToInt().coerceAtLeast(1)
          Bitmap.createBitmap(width.roundToInt().coerceAtLeast(1), height, Bitmap.Config.ARGB_8888).also {
            it.eraseColor(Color.WHITE)
            page.render(it, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
          }
        }
      }
      // A picture that is only half written must never be found under its name.
      val part = File("$to.part")
      part.outputStream().use { picture.compress(Bitmap.CompressFormat.JPEG, 92, it) }
      picture.recycle()
      if (!part.renameTo(File(to))) throw IOException("The page couldn't be kept.")
    }.runOnQueue(queue)

    OnDestroy { thread.close() }
  }

  private fun <T> read(path: String, use: (PdfRenderer) -> T): T =
    try {
      ParcelFileDescriptor.open(File(path), ParcelFileDescriptor.MODE_READ_ONLY).use { file -> PdfRenderer(file).use(use) }
    } catch (error: Exception) {
      throw UnreadablePDF(error)
    }
}

private class UnreadablePDF(cause: Exception) : CodedException("This PDF couldn't be read.", cause)
