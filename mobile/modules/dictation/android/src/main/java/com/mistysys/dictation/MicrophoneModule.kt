package com.mistysys.dictation

import android.content.Context
import android.media.MediaPlayer
import android.media.MediaRecorder
import android.os.Build
import android.os.Handler
import android.os.Looper
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.io.File
import kotlin.math.sqrt

/** Records a few seconds and plays them back, so a person can hear how their microphone sounds. The sound never leaves the phone. */
class MicrophoneModule : Module() {
  private var test: MicrophoneTest? = null
  private val main = Handler(Looper.getMainLooper())

  override fun definition() = ModuleDefinition {
    Name("MistyMicrophone")
    Events("level", "recorded", "played")

    AsyncFunction("record") {
      test?.discard()
      val context = appContext.reactContext ?: throw NoMicrophone("Misty isn't ready yet. Try again.")
      val next = MicrophoneTest(
        context,
        main,
        level = { sendEvent("level", mapOf("level" to it)) },
        recorded = { sendEvent("recorded", mapOf("problem" to it)) },
        played = { sendEvent("played", emptyMap<String, Any>()) },
      )
      test = next
      try {
        next.record()
      } catch (cause: Exception) {
        next.discard()
        throw NoMicrophone("The microphone couldn't be started. Another app may be using it.")
      }
      Unit
    }.runOnQueue(Queues.MAIN)

    AsyncFunction("play") {
      try {
        test?.play()
      } catch (cause: Exception) {
        throw NoMicrophone("Couldn't play the recording.")
      }
      Unit
    }.runOnQueue(Queues.MAIN)

    Function("finish") {
      main.post { test?.finish() }
      Unit
    }
    Function("pause") {
      main.post { test?.pause() }
      Unit
    }
    Function("discard") {
      main.post {
        test?.discard()
        test = null
      }
      Unit
    }
    OnDestroy { main.post { test?.discard() } }
  }
}

class NoMicrophone(said: String) : CodedException(said)

/** One recording. Only used on the main thread. */
private class MicrophoneTest(
  private val context: Context,
  private val main: Handler,
  private val level: (Double) -> Unit,
  private val recorded: (String?) -> Unit,
  private val played: () -> Unit,
) {
  private val file = File(context.cacheDir, "microphone-test.m4a")
  private var recorder: MediaRecorder? = null
  private var player: MediaPlayer? = null
  private val measure = object : Runnable {
    override fun run() {
      val now = recorder ?: return
      // The root makes quiet speech show too.
      level(sqrt(now.maxAmplitude / 32767.0))
      main.postDelayed(this, 100)
    }
  }

  fun record() {
    @Suppress("DEPRECATION")
    val next = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) MediaRecorder(context) else MediaRecorder()
    recorder = next
    next.setAudioSource(MediaRecorder.AudioSource.MIC)
    next.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
    next.setAudioEncoder(MediaRecorder.AudioEncoder.AAC)
    next.setAudioSamplingRate(44_100)
    next.setAudioEncodingBitRate(96_000)
    next.setMaxDuration(10_000)
    next.setOutputFile(file.path)
    next.setOnInfoListener { _, what, _ -> if (what == MediaRecorder.MEDIA_RECORDER_INFO_MAX_DURATION_REACHED) finish() }
    next.setOnErrorListener { _, _, _ -> finish() }
    next.prepare()
    next.start()
    main.post(measure)
  }

  fun finish() {
    val done = recorder ?: return
    recorder = null
    main.removeCallbacks(measure)
    // It throws when nothing was recorded yet, or when it stopped by itself.
    val stopped = runCatching { done.stop() }.isSuccess
    done.release()
    recorded(if (stopped || file.length() > 0) null else "No sound was recorded. Try again.")
  }

  fun play() {
    val now = player ?: MediaPlayer().also {
      player = it
      it.setDataSource(file.path)
      it.setOnCompletionListener { played() }
      it.prepare()
    }
    now.start()
  }

  fun pause() {
    player?.takeIf { it.isPlaying }?.pause()
  }

  fun discard() {
    main.removeCallbacks(measure)
    recorder?.let {
      runCatching { it.stop() }
      it.release()
    }
    recorder = null
    player?.release()
    player = null
    file.delete()
  }
}
