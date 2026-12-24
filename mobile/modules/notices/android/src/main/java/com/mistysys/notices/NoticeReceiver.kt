package com.mistysys.notices

import android.app.Activity
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import org.json.JSONObject

/** Hears a notice from Google's service, also while Misty is closed. */
class NoticeReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    if (isOrderedBroadcast) resultCode = Activity.RESULT_OK
    val message = intent.extras ?: return
    val channel = message.getString("subtype")?.takeIf { it.startsWith("wp:") }?.substring(3) ?: return
    val sealed = message.getByteArray("rawData") ?: return
    val pending = goAsync()
    Thread {
      // What can't be read isn't from the server this phone gave its keys to.
      runCatching { NoticeKeys.of(context, channel)?.let { JSONObject(it.open(sealed).decodeToString()) } }
        .getOrNull()
        ?.let { ShownNotices.tell(context, it) }
      GoogleMessaging.received(context, message) { pending.finish() }
    }.start()
  }
}
