package com.mistysys.notices

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.ServiceConnection
import android.os.Bundle
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Message
import android.os.Messenger
import android.os.RemoteException

/**
 * Asks the phone's Google Play services for a Web Push address, the way a browser does. The address belongs to the key
 * of one Misty server, so only that server can send to it, and Misty needs no Google project of its own.
 */
internal object GoogleMessaging {
  private const val PACKAGE = "com.google.android.gms"
  private const val SEND = 1
  private const val RECEIVED = 2
  private const val HANDLED = 3

  private val main = Handler(Looper.getMainLooper())

  /** What still waits for its turn. Only the main thread touches it. */
  private val waiting = ArrayDeque<(() -> Unit) -> Unit>()
  private var busy = false

  /** Answers on the main thread with the address, or nothing if Google can't be reached. */
  fun address(context: Context, channel: String, serverKey: String, told: (String?) -> Unit) = inTurn { done ->
    call(context, SEND, false, registration(channel, serverKey)) { answer ->
      // "0:<channel>:<token>", and the token can have colons itself.
      val token = answer?.getBundle("data")?.getString("registration_id")?.split(':', limit = 3)?.getOrNull(2)
      told(token?.let { "https://fcm.googleapis.com/fcm/send/$it" })
      done()
    }
  }

  fun forget(context: Context, channel: String, serverKey: String) = inTurn { done ->
    call(context, SEND, false, registration(channel, serverKey).apply { putString("delete", "1") }) { done() }
  }

  /** Two questions at once get two addresses, and Google soon drops one of them, so each waits for the one before. */
  private fun inTurn(ask: (done: () -> Unit) -> Unit) {
    main.post {
      waiting.addLast(ask)
      next()
    }
  }

  private fun next() {
    if (busy) return
    val ask = waiting.removeFirstOrNull() ?: return
    busy = true
    ask {
      busy = false
      next()
    }
  }

  /** Google sends a message again until it hears of it. */
  fun received(context: Context, message: Bundle, then: () -> Unit) =
    call(context, RECEIVED, true, about(message).apply { putBoolean("supports_message_handled", true) }) {
      call(context, HANDLED, true, about(message)) { then() }
    }

  private fun registration(channel: String, serverKey: String) = Bundle().apply {
    putString("scope", "GCM")
    for (name in listOf("sender", "subscription", "X-subscription")) putString(name, serverKey)
    for (name in listOf("subtype", "X-subtype")) putString(name, "wp:$channel")
    putString("kid", "0:$channel")
  }

  private fun about(message: Bundle) = Bundle().apply {
    message.getString("google.message_id")?.let { putString("google.message_id", it) }
    if (message.containsKey("google.product_id")) putInt("google.product_id", message.getInt("google.product_id"))
  }

  private fun call(context: Context, what: Int, oneWay: Boolean, data: Bundle, told: (Bundle?) -> Unit) {
    val app = context.applicationContext
    main.post {
      var over = false
      lateinit var connection: ServiceConnection
      fun end(answer: Bundle?) {
        if (over) return
        over = true
        main.removeCallbacksAndMessages(connection)
        runCatching { app.unbindService(connection) }
        told(answer)
      }
      val replies = Messenger(object : Handler(Looper.getMainLooper()) {
        override fun handleMessage(message: Message) = end(message.data.takeUnless { it.getBoolean("unsupported", false) })
      })
      connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName, binder: IBinder) {
          val message = Message.obtain().also {
            it.what = what
            it.arg1 = 1
            it.replyTo = replies
            it.data = Bundle().apply {
              putBoolean("oneWay", oneWay)
              putString("pkg", app.packageName)
              putBundle("data", data)
            }
          }
          try {
            Messenger(binder).send(message)
          } catch (_: RemoteException) {
            end(null)
          }
        }

        override fun onServiceDisconnected(name: ComponentName) = end(null)
        override fun onNullBinding(name: ComponentName) = end(null)
        override fun onBindingDied(name: ComponentName) = end(null)
      }
      val service = Intent("com.google.android.c2dm.intent.REGISTER").setPackage(PACKAGE)
      val found = runCatching { app.bindService(service, connection, Context.BIND_AUTO_CREATE) }.getOrDefault(false)
      // A broadcast has ten seconds in all, and it asks twice.
      if (found) main.postDelayed({ end(null) }, connection, if (oneWay) 3_000 else 10_000) else end(null)
    }
  }
}
