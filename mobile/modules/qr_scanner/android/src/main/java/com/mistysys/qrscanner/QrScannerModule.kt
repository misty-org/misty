package com.mistysys.qrscanner

import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import expo.modules.kotlin.Promise
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

/** Scans QR codes on-device with CameraX + ZXing. Camera frames never leave the phone. */
class QrScannerModule : Module() {
  private var pending: Promise? = null

  override fun definition() = ModuleDefinition {
    Name("MistyQrScanner")

    AsyncFunction("scan") { promise: Promise ->
      if (pending != null) {
        promise.reject(ScanFailed("A QR scan is already open."))
        return@AsyncFunction
      }
      val context = appContext.reactContext
      if (context == null) {
        promise.reject(ScanFailed("Misty isn't ready to open the camera. Try again."))
        return@AsyncFunction
      }
      val granted = ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
        PackageManager.PERMISSION_GRANTED
      if (!granted) {
        promise.reject(CameraPermissionDenied())
        return@AsyncFunction
      }
      if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY)) {
        promise.reject(CameraUnavailable())
        return@AsyncFunction
      }
      val activity = appContext.currentActivity
      if (activity == null) {
        promise.reject(ScanFailed("Misty isn't ready to open the camera. Try again."))
        return@AsyncFunction
      }
      pending = promise
      @Suppress("DEPRECATION")
      activity.startActivityForResult(Intent(activity, QrScannerActivity::class.java), SCAN_REQUEST)
    }.runOnQueue(Queues.MAIN)

    OnActivityResult { _, result ->
      if (result.requestCode != SCAN_REQUEST) return@OnActivityResult
      val promise = pending ?: return@OnActivityResult
      pending = null
      when (result.resultCode) {
        Activity.RESULT_OK -> {
          val value = result.data?.getStringExtra(QrScannerActivity.EXTRA_VALUE)?.trim()
          promise.resolve(if (value.isNullOrEmpty()) null else value)
        }
        QrScannerActivity.RESULT_ERROR -> {
          val errorCode = result.data?.getStringExtra(QrScannerActivity.EXTRA_ERROR_CODE)
          val errorMessage = result.data?.getStringExtra(QrScannerActivity.EXTRA_ERROR_MESSAGE)
          when (errorCode) {
            "ERR_CAMERA_DENIED" -> promise.reject(CameraPermissionDenied())
            "ERR_CAMERA_UNAVAILABLE" -> promise.reject(CameraUnavailable())
            else -> promise.reject(ScanFailed(errorMessage ?: "Could not start the camera."))
          }
        }
        else -> promise.resolve(null)
      }
    }

    OnDestroy {
      pending?.resolve(null)
      pending = null
    }
  }

  private companion object {
    const val SCAN_REQUEST = 7341
  }
}

private class CameraPermissionDenied : CodedException(
  "ERR_CAMERA_DENIED",
  "Camera access is off. Allow camera access in this phone's settings, or enter the pairing code below.",
  null,
)

private class CameraUnavailable : CodedException(
  "ERR_CAMERA_UNAVAILABLE",
  "No camera is available on this device. Enter or paste the pairing code below.",
  null,
)

private class ScanFailed(message: String) : CodedException("ERR_QR_SCAN_FAILED", message, null)
