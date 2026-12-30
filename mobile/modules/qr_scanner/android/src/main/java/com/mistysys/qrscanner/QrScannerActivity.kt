package com.mistysys.qrscanner

import android.Manifest
import android.app.Activity
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.PorterDuff
import android.graphics.PorterDuffXfermode
import android.graphics.RectF
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.TextView
import androidx.appcompat.app.AppCompatActivity
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.MultiFormatReader
import com.google.zxing.NotFoundException
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

class QrScannerActivity : AppCompatActivity() {
  private lateinit var previewView: PreviewView
  private lateinit var analysisExecutor: ExecutorService
  private var cameraProvider: ProcessCameraProvider? = null
  private val delivered = AtomicBoolean(false)

  private val reader = MultiFormatReader().apply {
    setHints(
      mapOf(
        DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
        DecodeHintType.TRY_HARDER to true,
      ),
    )
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    super.onCreate(savedInstanceState)

    if (ContextCompat.checkSelfPermission(this, Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
      finishWithError("ERR_CAMERA_DENIED", "Camera access is off.")
      return
    }

    analysisExecutor = Executors.newSingleThreadExecutor()
    setContentView(buildLayout())
    startCamera()
  }

  override fun onDestroy() {
    cameraProvider?.unbindAll()
    if (::analysisExecutor.isInitialized) {
      analysisExecutor.shutdown()
    }
    super.onDestroy()
  }

  private fun buildLayout(): View {
    val root = FrameLayout(this).apply {
      setBackgroundColor(Color.BLACK)
    }

    previewView = PreviewView(this).apply {
      layoutParams = FrameLayout.LayoutParams(
        FrameLayout.LayoutParams.MATCH_PARENT,
        FrameLayout.LayoutParams.MATCH_PARENT,
      )
      implementationMode = PreviewView.ImplementationMode.COMPATIBLE
      scaleType = PreviewView.ScaleType.FILL_CENTER
    }
    root.addView(previewView)

    val overlay = ViewfinderOverlay(this).apply {
      layoutParams = FrameLayout.LayoutParams(
        FrameLayout.LayoutParams.MATCH_PARENT,
        FrameLayout.LayoutParams.MATCH_PARENT,
      )
    }
    root.addView(overlay)

    val dp = resources.displayMetrics.density
    val topBox = LinearLayout(this).apply {
      orientation = LinearLayout.VERTICAL
      gravity = Gravity.CENTER_HORIZONTAL
      setPadding((24 * dp).toInt(), (24 * dp).toInt(), (24 * dp).toInt(), 0)
      layoutParams = FrameLayout.LayoutParams(
        FrameLayout.LayoutParams.MATCH_PARENT,
        FrameLayout.LayoutParams.WRAP_CONTENT,
        Gravity.TOP,
      )
    }
    topBox.addView(
      TextView(this).apply {
        text = "Scan QR code"
        setTextColor(Color.WHITE)
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
        gravity = Gravity.CENTER
      },
    )
    topBox.addView(
      TextView(this).apply {
        text = "Point your camera at the QR code in Misty on your computer."
        setTextColor(Color.argb(215, 255, 255, 255))
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        gravity = Gravity.CENTER
        setPadding(0, (8 * dp).toInt(), 0, 0)
      },
    )
    root.addView(topBox)

    val cancelButton = Button(this).apply {
      text = "Cancel"
      isAllCaps = false
      setTextColor(Color.WHITE)
      setBackgroundColor(Color.argb(72, 255, 255, 255))
      setPadding((24 * dp).toInt(), (10 * dp).toInt(), (24 * dp).toInt(), (10 * dp).toInt())
      contentDescription = "Cancel QR code scan"
      setOnClickListener {
        setResult(Activity.RESULT_CANCELED)
        finish()
      }
      layoutParams = FrameLayout.LayoutParams(
        FrameLayout.LayoutParams.WRAP_CONTENT,
        FrameLayout.LayoutParams.WRAP_CONTENT,
        Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL,
      ).apply {
        bottomMargin = (32 * dp).toInt()
      }
    }
    root.addView(cancelButton)

    ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
      val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars())
      topBox.setPadding((24 * dp).toInt(), bars.top + (20 * dp).toInt(), (24 * dp).toInt(), 0)
      val params = cancelButton.layoutParams as FrameLayout.LayoutParams
      params.bottomMargin = bars.bottom + (28 * dp).toInt()
      cancelButton.layoutParams = params
      insets
    }

    return root
  }

  private fun startCamera() {
    val providerFuture = ProcessCameraProvider.getInstance(this)
    providerFuture.addListener(
      {
        try {
          val provider = providerFuture.get()
          cameraProvider = provider

          val selector = when {
            provider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA) -> CameraSelector.DEFAULT_BACK_CAMERA
            provider.hasCamera(CameraSelector.DEFAULT_FRONT_CAMERA) -> CameraSelector.DEFAULT_FRONT_CAMERA
            else -> {
              finishWithError("ERR_CAMERA_UNAVAILABLE", "No camera is available on this device.")
              return@addListener
            }
          }

          val preview = Preview.Builder().build().also {
            it.surfaceProvider = previewView.surfaceProvider
          }
          val analysis = ImageAnalysis.Builder()
            .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
            .build()
            .also {
              it.setAnalyzer(analysisExecutor) { proxy -> analyzeFrame(proxy) }
            }

          provider.unbindAll()
          provider.bindToLifecycle(this, selector, preview, analysis)
        } catch (_: Exception) {
          finishWithError("ERR_QR_SCAN_FAILED", "Could not start the camera. Another app may be using it.")
        }
      },
      ContextCompat.getMainExecutor(this),
    )
  }

  private fun analyzeFrame(image: ImageProxy) {
    try {
      if (delivered.get()) return
      val plane = image.planes.firstOrNull() ?: return
      val width = image.width
      val height = image.height
      if (width <= 0 || height <= 0) return

      val yBytes = extractLuminance(plane.buffer, plane.rowStride, width, height)
      val source = PlanarYUVLuminanceSource(yBytes, width, height, 0, 0, width, height, false)

      val text = decode(BinaryBitmap(HybridBinarizer(source)))
        ?: decode(BinaryBitmap(GlobalHistogramBinarizer(source)))
      if (!text.isNullOrBlank() && delivered.compareAndSet(false, true)) {
        runOnUiThread {
          setResult(Activity.RESULT_OK, Intent().putExtra(EXTRA_VALUE, text.trim()))
          finish()
        }
      }
    } finally {
      image.close()
    }
  }

  private fun decode(bitmap: BinaryBitmap): String? {
    return try {
      reader.decodeWithState(bitmap).text
    } catch (_: NotFoundException) {
      null
    } catch (_: Exception) {
      null
    } finally {
      reader.reset()
    }
  }

  private fun extractLuminance(buffer: java.nio.ByteBuffer, rowStride: Int, width: Int, height: Int): ByteArray {
    val duplicate = buffer.duplicate()
    duplicate.rewind()
    val out = ByteArray(width * height)
    if (rowStride == width && duplicate.remaining() >= out.size) {
      duplicate.get(out)
      return out
    }
    val row = ByteArray(rowStride)
    for (y in 0 until height) {
      val toRead = minOf(rowStride, duplicate.remaining())
      if (toRead <= 0) break
      duplicate.get(row, 0, toRead)
      System.arraycopy(row, 0, out, y * width, minOf(width, toRead))
    }
    return out
  }

  private fun finishWithError(code: String, message: String) {
    if (!delivered.compareAndSet(false, true)) return
    setResult(
      RESULT_ERROR,
      Intent()
        .putExtra(EXTRA_ERROR_CODE, code)
        .putExtra(EXTRA_ERROR_MESSAGE, message),
    )
    finish()
  }

  companion object {
    const val EXTRA_VALUE = "value"
    const val EXTRA_ERROR_CODE = "error_code"
    const val EXTRA_ERROR_MESSAGE = "error_message"
    const val RESULT_ERROR = Activity.RESULT_FIRST_USER + 1
  }
}

private class ViewfinderOverlay(context: Context) : View(context) {
  private val scrimPaint = Paint().apply {
    color = Color.argb(140, 0, 0, 0)
    style = Paint.Style.FILL
  }
  private val clearPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    xfermode = PorterDuffXfermode(PorterDuff.Mode.CLEAR)
  }
  private val borderPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
    color = Color.argb(230, 255, 255, 255)
    style = Paint.Style.STROKE
    strokeWidth = 2.5f * context.resources.displayMetrics.density
  }
  private val rect = RectF()

  init {
    setLayerType(LAYER_TYPE_SOFTWARE, null)
  }

  override fun onDraw(canvas: Canvas) {
    super.onDraw(canvas)
    val side = minOf(width, height) * 0.66f
    val left = (width - side) / 2f
    val top = (height - side) / 2f
    val radius = 18f * resources.displayMetrics.density
    rect.set(left, top, left + side, top + side)

    canvas.drawRect(0f, 0f, width.toFloat(), height.toFloat(), scrimPaint)
    canvas.drawRoundRect(rect, radius, radius, clearPaint)
    canvas.drawRoundRect(rect, radius, radius, borderPaint)
  }
}
