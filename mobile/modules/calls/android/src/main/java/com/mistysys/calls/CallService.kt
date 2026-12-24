package com.mistysys.calls

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.annotation.RequiresApi

/** Keeps a call going while another app is in front. Android ends the microphone of an app that shows nothing of it. */
@RequiresApi(Build.VERSION_CODES.O)
class CallService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val manager = getSystemService(NotificationManager::class.java)
    manager.createNotificationChannel(NotificationChannel(CHANNEL, "Calls", NotificationManager.IMPORTANCE_LOW))
    val open = packageManager.getLaunchIntentForPackage(packageName)
    val shown = Notification.Builder(this, CHANNEL)
      .setSmallIcon(R.drawable.misty_call)
      .setContentTitle("In a call")
      .setContentText(intent?.getStringExtra(NAME))
      .setCategory(Notification.CATEGORY_CALL)
      .setOngoing(true)
      .setContentIntent(open?.let { PendingIntent.getActivity(this, 0, it, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT) })
      .build()
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
      startForeground(ID, shown)
    } else {
      // Someone who only listens may not have allowed the microphone.
      val speaks = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
      val kind = ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK or (if (speaks) ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE else 0)
      startForeground(ID, shown, kind)
    }
    return START_NOT_STICKY
  }

  /** The app was swiped away, and the call with it. */
  override fun onTaskRemoved(rootIntent: Intent?) = stopSelf()

  companion object {
    private const val CHANNEL = "calls"
    private const val NAME = "name"
    private const val ID = 7301

    fun start(context: Context, name: String) {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
      context.startForegroundService(Intent(context, CallService::class.java).putExtra(NAME, name))
    }

    fun stop(context: Context) {
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
      context.stopService(Intent(context, CallService::class.java))
    }
  }
}
