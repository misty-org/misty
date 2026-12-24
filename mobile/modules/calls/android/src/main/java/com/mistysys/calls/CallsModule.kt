package com.mistysys.calls

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.MediaPlayer
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.util.Rational
import androidx.annotation.RequiresApi
import androidx.core.app.OnPictureInPictureModeChangedProvider
import androidx.core.app.PictureInPictureModeChangedInfo
import androidx.core.util.Consumer
import com.facebook.react.bridge.Arguments
import com.facebook.react.bridge.ReactContext
import com.facebook.react.jstasks.HeadlessJsTaskConfig
import com.facebook.react.jstasks.HeadlessJsTaskContext
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

/** The name `modules/calls/index.ts` gives the task that lasts as long as a call. */
private const val TASK = "MistyCall"

/** What a call needs of Android itself: it goes on behind other apps, and its picture can stay over them. */
class CallsModule : Module() {
  private var pictured = false
  private var watched: Activity? = null
  private var task: Int? = null
  private val changed = Consumer<PictureInPictureModeChangedInfo> { sendEvent("small", mapOf("on" to it.isInPictureInPictureMode)) }

  override fun definition() = ModuleDefinition {
    Name("MistyCalls")
    Events("small", "sharing")

    Function("began") { name: String ->
      val context = appContext.reactContext ?: return@Function
      // Android refuses this to an app that isn't in front. The call itself still works.
      runCatching { CallService.start(context, name) }.onFailure { Log.w("MistyCalls", "The call can't go on behind other apps", it) }
      onMain { awake(true) }
    }

    Function("ended") {
      appContext.reactContext?.let(CallService::stop)
      onMain { awake(false) }
    }

    /** Plays a short sound along with the call, wherever the call is heard. */
    AsyncFunction("play") { file: Uri ->
      val context = appContext.reactContext ?: return@AsyncFunction
      val heard = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_VOICE_COMMUNICATION)
        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
        .build()
      MediaPlayer().apply {
        setAudioAttributes(heard)
        setOnCompletionListener { it.release() }
        setOnErrorListener { player, _, _ -> player.release().let { true } }
        setDataSource(context, file)
        setOnPreparedListener { it.start() }
        prepareAsync()
      }
      Unit
    }

    /** Whether leaving Misty keeps the call's picture over the other app. */
    AsyncFunction("setPicture") { on: Boolean ->
      pictured = on
      appContext.currentActivity?.let(::prepare)
    }.runOnQueue(Queues.MAIN)

    OnActivityEntersForeground { appContext.currentActivity?.let(::prepare) }

    // From Android 12 the system does this by itself.
    OnUserLeavesActivity {
      val activity = appContext.currentActivity
      if (pictured && activity != null && Build.VERSION.SDK_INT in Build.VERSION_CODES.O until Build.VERSION_CODES.S && can(activity))
        runCatching { activity.enterPictureInPictureMode(params(true)) }
    }

    OnActivityDestroys {
      (watched as? OnPictureInPictureModeChangedProvider)?.removeOnPictureInPictureModeChangedListener(changed)
      watched = null
    }
  }

  private fun onMain(work: () -> Unit) {
    Handler(Looper.getMainLooper()).post(work)
  }

  /**
   * React Native stops the app's timers while something covers it, even a system question. A call says that it is
   * still there with one, and is ended without it. They go on for as long as a task of this kind runs.
   */
  private fun awake(on: Boolean) {
    val context = appContext.reactContext as? ReactContext ?: return
    val tasks = HeadlessJsTaskContext.getInstance(context)
    task?.let { if (tasks.isTaskRunning(it)) tasks.finishTask(it) }
    task = null
    if (on) task = runCatching { tasks.startTask(HeadlessJsTaskConfig(TASK, Arguments.createMap(), 0, true)) }
      .onFailure { Log.w("MistyCalls", "The call can't stay awake behind other apps", it) }.getOrNull()
  }

  private fun can(activity: Activity) = activity.packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)

  @RequiresApi(Build.VERSION_CODES.O)
  private fun params(on: Boolean) = PictureInPictureParams.Builder().setAspectRatio(Rational(9, 16)).also {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) it.setAutoEnterEnabled(on)
  }.build()

  private fun prepare(activity: Activity) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O || !can(activity)) return
    if (watched !== activity) {
      (watched as? OnPictureInPictureModeChangedProvider)?.removeOnPictureInPictureModeChangedListener(changed)
      (activity as? OnPictureInPictureModeChangedProvider)?.addOnPictureInPictureModeChangedListener(changed)
      watched = activity
    }
    runCatching { activity.setPictureInPictureParams(params(pictured)) }
  }
}
