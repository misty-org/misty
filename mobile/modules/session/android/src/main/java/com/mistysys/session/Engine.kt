package com.mistysys.session

import android.content.Context
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicLong

/** The sign-in engine in `modules/session/engine/crate`, through `engine/jni.c`. */
internal object Engine {
  private val waiting = ConcurrentHashMap<Long, (String) -> Unit>()
  private val last = AtomicLong()

  init {
    System.loadLibrary("misty_session")
  }

  /** Has the engine check servers' certificates the way Android does, with the phone's own list. It comes before anything else. */
  @JvmStatic
  external fun trust(context: Context)

  fun setUp(about: String) = setUp(about.encodeToByteArray())

  /** `answered` is called once, on a thread of the engine's own. */
  fun ask(ask: String, answered: (String) -> Unit) {
    val call = last.incrementAndGet()
    waiting[call] = answered
    start(ask.encodeToByteArray(), call)
  }

  fun stop(id: String) = stop(id.encodeToByteArray())

  @JvmStatic
  private external fun setUp(about: ByteArray)

  @JvmStatic
  private external fun start(ask: ByteArray, call: Long)

  @JvmStatic
  private external fun stop(id: ByteArray)

  /** Called by the engine. */
  @JvmStatic
  fun told(call: Long, answer: ByteArray) {
    waiting.remove(call)?.invoke(answer.decodeToString())
  }
}
