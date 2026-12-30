package com.mistysys.notices

import android.app.NotificationManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import expo.modules.kotlin.Promise
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import org.json.JSONObject

class NoticesModule : Module() {
  private val context: Context get() = requireNotNull(appContext.reactContext)
  private val asked get() = context.getSharedPreferences("misty.notices", Context.MODE_PRIVATE)

  override fun definition() = ModuleDefinition {
    Name("MistyNotices")
    Events("open")

    OnActivityEntersForeground { ShownNotices.open = true }
    OnActivityEntersBackground { ShownNotices.open = false }
    OnNewIntent { intent -> take(intent)?.let { sendEvent("open", it) } }

    /** The notification Misty was opened with. It is given only once. */
    Function("takeOpened") { appContext.currentActivity?.intent?.let(::take) }

    /** Says how an answer went. Without a title it went well, and its notification goes away. */
    AsyncFunction("answered") { id: String, title: String?, body: String?, shown: Boolean -> NoticeAnswerService.finish(context, id, title, body, shown) }

    AsyncFunction("clear") { code: String, space: String?, channel: String? -> ShownNotices.clear(context, code, space, channel) }

    Function("clearAll") { ShownNotices.clearAll(context) }

    /** What the person lets notifications do, in Android's own settings. */
    AsyncFunction("allowed") { ShownNotices.allowed(context) }

    AsyncFunction("openSettings") {
      val settings = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
      } else {
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))
      }
      context.startActivity(settings.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    /** `answered` is true once Android's question was put. It puts it only twice, and then answers no by itself. */
    AsyncFunction("mayNotify") { answered: Boolean ->
      if (answered) asked.edit().putBoolean("asked", true).apply()
      when {
        context.getSystemService(NotificationManager::class.java)?.areNotificationsEnabled() == true -> "granted"
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !asked.getBoolean("asked", false) -> "unasked"
        else -> "denied"
      }
    }

    /** Where a server sends this phone's notices, or nothing if the phone has no Google services or they didn't answer. */
    AsyncFunction("pushAddress") { serverKey: String, promise: Promise ->
      val (channel, keys) = NoticeKeys.forServer(context, serverKey)
      GoogleMessaging.address(context, channel, serverKey) { endpoint ->
        promise.resolve(endpoint?.let { mapOf("endpoint" to it, "p256dh" to keys.p256dh, "auth" to keys.auth.text()) })
      }
    }

    /** Without its keys this phone can't read what is still sent to it. */
    Function("stopNotifying") {
      val known = NoticeKeys.all(context)
      NoticeKeys.forgetAll(context)
      known.forEach { (channel, keys) -> GoogleMessaging.forget(context, channel, keys.serverKey) }
      ShownNotices.clearAll(context)
    }
  }

  private fun take(intent: Intent): Map<String, Any?>? {
    val text = intent.getStringExtra(ShownNotices.EXTRA) ?: return null
    intent.removeExtra(ShownNotices.EXTRA)
    val notice = runCatching { JSONObject(text) }.getOrNull() ?: return null
    return notice.keys().asSequence().associateWith { notice.get(it) }
  }
}
