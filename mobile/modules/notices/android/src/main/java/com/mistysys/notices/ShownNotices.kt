package com.mistysys.notices

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.RemoteInput
import android.content.Context
import android.content.Intent
import android.graphics.drawable.Icon
import android.net.Uri
import android.os.Build
import org.json.JSONObject

/**
 * The notifications themselves. iOS is given their words by the server; Android works them out here, from the same
 * counts and names. See `internal/platform/push` in misty-server.
 */
internal object ShownNotices {
  const val EXTRA = "misty"

  /** Misty shows news itself while it is open, so nothing covers it. */
  @Volatile
  var open = false

  private enum class Kind(val id: String, val title: String) {
    CHATS("chats", "Space messages"),
    AGENTS("agents", "Agents"),
    TASKS("tasks", "Tasks"),
    ACCOUNT("account", "Your account"),
  }

  fun tell(context: Context, notice: JSONObject) {
    val code = notice.optString("code")
    val (space, channel) = notice.optString("space") to notice.optString("channel")
    if (code == "read") return clear(context, "chat", space, channel)
    if (open) return
    val kind = when {
      code == "chat" -> Kind.CHATS
      code == "agents" -> Kind.AGENTS
      code == "tasks" -> Kind.TASKS
      code.startsWith("security.") -> Kind.ACCOUNT
      else -> return
    }
    val (title, body) = words(code, notice) ?: return
    show(context, kind, notice, title, body, answers(context, notice, false))
  }

  /** While an answer is on its way, so that nobody gives it twice. */
  fun working(context: Context, notice: JSONObject, action: String) =
    show(context, Kind.AGENTS, notice, if (action == "show") "Getting what it says" else "Sending your answer", null, emptyList(), true)

  /** How an answer went, or what the agent asks once the person wanted to see it. The phone's own settings keep it off a locked screen. */
  fun said(context: Context, notice: JSONObject, title: String, body: String?, shown: Boolean) =
    show(context, Kind.AGENTS, notice, title, body, if (shown) answers(context, notice, true) else emptyList(), shown)

  /**
   * What can be done on the notification itself. The server names the request only when there is just one. A request can
   * be allowed, and a question answered, only once the notification has shown it: nobody says yes to something unseen.
   */
  private fun answers(context: Context, notice: JSONObject, shown: Boolean): List<Notification.Action> {
    if (notice.optString("code") != "agents" || notice.optString("conversation").isEmpty() || notice.optString("turn").isEmpty()) return emptyList()
    val show = button(context, notice, "show", "Show")
    return when (notice.optString("ask")) {
      "approval" -> listOf(if (shown) button(context, notice, "allow", "Allow") else show, button(context, notice, "deny", "Don’t allow"))
      "question" -> listOf(if (shown) button(context, notice, "reply", "Answer", "Your answer") else show)
      "reply" -> listOfNotNull(button(context, notice, "reply", "Reply", "What next?"), show.takeUnless { shown })
      else -> emptyList()
    }
  }

  private fun button(context: Context, notice: JSONObject, action: String, label: String, hint: String? = null): Notification.Action {
    val intent = Intent(context, NoticeAnswerService::class.java)
      // Two requests never share a button, so a late press can't answer the wrong one.
      .setData(Uri.fromParts("misty-answer", "${notice.optString("turn")}/${notice.optString("request")}/$action", null))
      .putExtra(EXTRA, notice.toString())
      .putExtra(NoticeAnswerService.ACTION, action)
    // What was typed is put into the intent, which a fixed one wouldn't take.
    val change = if (hint != null && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else if (hint != null) 0 else PendingIntent.FLAG_IMMUTABLE
    val pressed = PendingIntent.getService(context, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or change)
    return Notification.Action.Builder(Icon.createWithResource(context, R.drawable.misty_notice), label, pressed).apply {
      if (hint != null) addRemoteInput(RemoteInput.Builder(NoticeAnswerService.TYPED).setLabel(hint).build())
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) setAuthenticationRequired(true)
    }.build()
  }

  private fun show(context: Context, kind: Kind, notice: JSONObject, title: String, body: String?, actions: List<Notification.Action>, silent: Boolean = false) {
    val manager = context.getSystemService(NotificationManager::class.java) ?: return
    val tag = tagOf(notice.optString("code"), notice.optString("space"), notice.optString("channel"))
    val launch = context.packageManager.getLaunchIntentForPackage(context.packageName) ?: return
    launch.addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP).putExtra(EXTRA, notice.toString())
    val tapped = PendingIntent.getActivity(context, tag.hashCode(), launch, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
    val quiet = silent || notice.optBoolean("quiet")
    val shown = builder(context, manager, kind)
      .setSmallIcon(R.drawable.misty_notice)
      .setContentTitle(title)
      .setContentText(body)
      .setStyle(Notification.BigTextStyle().bigText(body))
      .apply { actions.forEach { addAction(it) } }
      .setContentIntent(tapped)
      .setAutoCancel(true)
      .setNumber(notice.optInt("messages") + notice.optInt("needs_you"))
      .setWhen(notice.optLong("at", System.currentTimeMillis()))
      .setShowWhen(true)
      // One that only updates the one already there does it without a sound.
      .setOnlyAlertOnce(quiet)
      .setCategory(if (kind == Kind.CHATS) Notification.CATEGORY_MESSAGE else Notification.CATEGORY_STATUS)
      .build()
    // Without the person's permission Android drops it.
    manager.notify(tag, 0, shown)
  }

  /** Takes away the notification about a chat, or the one about agents or tasks. */
  fun clear(context: Context, code: String, space: String?, channel: String?) {
    context.getSystemService(NotificationManager::class.java)?.cancel(tagOf(code, space, channel), 0)
  }

  fun clearAll(context: Context) {
    context.getSystemService(NotificationManager::class.java)?.cancelAll()
  }

  /** Each kind can be changed by itself, so one that still counts or sounds is enough. A kind nobody has met yet does both. */
  fun allowed(context: Context): Map<String, Boolean> {
    val manager = context.getSystemService(NotificationManager::class.java)
    if (manager == null || !manager.areNotificationsEnabled()) return mapOf("count" to false, "sound" to false)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return mapOf("count" to true, "sound" to true)
    val kinds = Kind.entries.map { manager.getNotificationChannel(it.id) }
    return mapOf(
      "count" to kinds.any { it == null || (it.importance > NotificationManager.IMPORTANCE_NONE && it.canShowBadge()) },
      "sound" to kinds.any { it == null || (it.importance >= NotificationManager.IMPORTANCE_DEFAULT && it.sound != null) },
    )
  }

  private fun tagOf(code: String, space: String?, channel: String?) = if (code == "chat") "$code:$space/$channel" else code

  @Suppress("DEPRECATION")
  private fun builder(context: Context, manager: NotificationManager, kind: Kind): Notification.Builder {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return Notification.Builder(context).setDefaults(Notification.DEFAULT_ALL)
    // Each can be turned off by itself in the phone's settings.
    manager.createNotificationChannel(NotificationChannel(kind.id, kind.title, NotificationManager.IMPORTANCE_HIGH))
    return Notification.Builder(context, kind.id)
  }

  private fun words(code: String, notice: JSONObject): Pair<String, String?>? {
    val who = notice.optString("who")
    return when (code) {
      "security.new_sign_in" -> "New sign-in to your account" to who
      "security.session_revoked" -> "A session was signed out" to who
      "security.second_factor_changed" -> "Two-factor sign-in changed" to null
      "chat" -> notice.optString("title") to chatWords(notice.optInt("messages"), notice.optInt("mentions"), who)
      "agents" -> agentWords(notice.optInt("needs_you"), notice.optInt("finished"))
      "tasks" -> taskWords(notice.optInt("assigned"), notice.optInt("mentions"), notice.optInt("comments"), notice.optInt("due"))
      else -> null
    }
  }

  private fun chatWords(messages: Int, mentions: Int, who: String) = when {
    mentions == 1 && messages == 1 -> "$who mentioned you"
    mentions > 0 -> "${counted(messages, "new message")}, ${counted(mentions, "mention")}"
    messages == 1 -> "New message from $who"
    else -> "${counted(messages, "new message")} from $who"
  }

  private fun agentWords(needsYou: Int, finished: Int): Pair<String, String?> = when {
    needsYou == 1 && finished == 0 -> "An agent needs you" to null
    needsYou == 0 && finished == 1 -> "An agent finished" to null
    else -> "Your agents" to listOfNotNull(
      "$needsYou ${if (needsYou == 1) "needs you" else "need you"}".takeIf { needsYou > 0 },
      "$finished finished".takeIf { finished > 0 },
    ).joinToString(", ")
  }

  private fun taskWords(assigned: Int, mentions: Int, comments: Int, due: Int): Pair<String, String?> =
    if (assigned + mentions + comments + due == 1) {
      when {
        assigned == 1 -> "A task was assigned to you"
        mentions == 1 -> "You were mentioned in a task"
        comments == 1 -> "New comment on your task"
        else -> "A task is due"
      } to null
    } else {
      "Your tasks" to listOfNotNull(
        "$assigned assigned to you".takeIf { assigned > 0 },
        "$due due".takeIf { due > 0 },
        counted(mentions, "mention").takeIf { mentions > 0 },
        counted(comments, "new comment").takeIf { comments > 0 },
      ).joinToString(", ")
    }

  /** The server stops counting at 100. */
  private fun counted(count: Int, noun: String) = when {
    count == 1 -> "1 $noun"
    count >= 100 -> "99+ ${noun}s"
    else -> "$count ${noun}s"
  }
}
