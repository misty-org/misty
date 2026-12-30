package com.mistysys.notices

import android.app.KeyguardManager
import android.app.RemoteInput
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import com.facebook.react.HeadlessJsTaskService
import com.facebook.react.bridge.Arguments
import com.facebook.react.jstasks.HeadlessJsTaskConfig
import org.json.JSONObject
import java.util.UUID

/** Carries out what the person did on a notification itself, also while Misty is closed. The app's own code does it. */
class NoticeAnswerService : HeadlessJsTaskService() {
  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val started = super.onStartCommand(intent, flags, startId)
    if (started == START_NOT_STICKY) stopSelf(startId)
    // One that was cut off isn't given again by itself: nobody knows how far it came.
    return START_NOT_STICKY
  }

  override fun getTaskConfig(intent: Intent?): HeadlessJsTaskConfig? {
    val text = intent?.getStringExtra(ShownNotices.EXTRA) ?: return null
    val action = intent.getStringExtra(ACTION) ?: return null
    val notice = runCatching { JSONObject(text) }.getOrNull() ?: return null
    // Android 12 asks for the lock itself. Before that, a notification's buttons work on a locked phone.
    if (getSystemService(KeyguardManager::class.java)?.isDeviceLocked == true) {
      ShownNotices.said(this, notice, "Unlock your phone first", "Nothing was sent.", false)
      return null
    }
    val id = UUID.randomUUID().toString()
    val typed = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(TYPED)?.toString()
    ShownNotices.working(this, notice, action)
    val late = Runnable { finish(this, id, if (action == "show") "Misty couldn’t load it" else "Your answer may not have been sent", "Open the chat to see.", false) }
    pending[id] = notice to late
    main.postDelayed(late, PATIENCE)
    val data = Bundle().apply {
      putString("id", id)
      putString("action", action)
      putString("notice", text)
      typed?.let { putString("text", it) }
    }
    return HeadlessJsTaskConfig(TASK, Arguments.fromBundle(data), PATIENCE + 5_000, true)
  }

  companion object {
    const val ACTION = "action"
    const val TYPED = "typed"
    private const val TASK = "MistyNoticeAnswer"
    private const val PATIENCE = 40_000L

    private val main = Handler(Looper.getMainLooper())

    /** What isn't answered yet. Only the main thread touches it. */
    private val pending = mutableMapOf<String, Pair<JSONObject, Runnable>>()

    /** Ends an answer. With a title, the notification says how it went. Without one it goes away. */
    fun finish(context: Context, id: String, title: String?, body: String?, shown: Boolean) {
      val app = context.applicationContext
      main.post {
        val (notice, late) = pending.remove(id) ?: return@post
        main.removeCallbacks(late)
        if (title == null) ShownNotices.clear(app, notice.optString("code"), null, null) else ShownNotices.said(app, notice, title, body, shown)
      }
    }
  }
}
