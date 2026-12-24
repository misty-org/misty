package com.mistysys.dictation

import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import expo.modules.kotlin.exception.CodedException
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

/** Writes down what is said. Android does it on the phone, and where it can't, Misty doesn't dictate: the sound never leaves the phone. */
class DictationModule : Module() {
  private var listener: Listener? = null
  private val main = Handler(Looper.getMainLooper())

  override fun definition() = ModuleDefinition {
    Name("MistyDictation")
    Events("heard", "ended")

    AsyncFunction("start") {
      listener?.cancel()
      val context = appContext.reactContext ?: throw NoDictation("Misty isn't ready yet. Try again.")
      listener = Listener(
        context,
        main,
        heard = { sendEvent("heard", mapOf("words" to it)) },
        ended = { words, problem ->
          listener = null
          sendEvent("ended", mapOf("words" to words, "problem" to problem))
        },
      )
      Unit
    }.runOnQueue(Queues.MAIN)

    Function("finish") {
      main.post { listener?.finish() }
      Unit
    }
    Function("cancel") {
      main.post {
        listener?.cancel()
        listener = null
      }
      Unit
    }
    OnDestroy { main.post { listener?.cancel() } }
  }
}

class NoDictation(said: String) : CodedException(said)

/** One dictation. Only used on the main thread. */
private class Listener(
  context: Context,
  private val main: Handler,
  private val heard: (String) -> Unit,
  private val ended: (String, String?) -> Unit,
) : RecognitionListener {
  private val recognizer: SpeechRecognizer
  private val asked = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
    .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
    .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
  /** What was said before the last pause. Android ends there, and is asked to go on. */
  private var before = ""
  private var now = ""
  private var finishing = false
  private var over = false

  init {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || !SpeechRecognizer.isOnDeviceRecognitionAvailable(context)) {
      throw NoDictation("This phone can't write down speech by itself. The microphone on the keyboard may still work.")
    }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) asked.putExtra(RecognizerIntent.EXTRA_ENABLE_FORMATTING, RecognizerIntent.FORMATTING_OPTIMIZE_QUALITY)
    recognizer = SpeechRecognizer.createOnDeviceSpeechRecognizer(context)
    recognizer.setRecognitionListener(this)
    recognizer.startListening(asked)
  }

  private fun words() = listOf(before, now).filter { it.isNotEmpty() }.joinToString(" ")

  private fun take(results: Bundle?) {
    val next = results?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull()?.trim()
    if (next.isNullOrEmpty()) return
    now = next
    heard(words())
  }

  private fun goOn() {
    before = words()
    now = ""
    if (finishing) end(null) else recognizer.startListening(asked)
  }

  fun finish() {
    if (over || finishing) return
    finishing = true
    recognizer.stopListening()
    // Android doesn't always send a last answer.
    main.postDelayed({ end(null) }, 3000)
  }

  fun cancel() {
    if (over) return
    over = true
    recognizer.destroy()
  }

  private fun end(problem: String?) {
    if (over) return
    over = true
    recognizer.destroy()
    ended(words(), problem)
  }

  override fun onPartialResults(partialResults: Bundle?) {
    if (!over) take(partialResults)
  }

  override fun onResults(results: Bundle?) {
    if (over) return
    take(results)
    goOn()
  }

  override fun onError(error: Int) {
    if (over) return
    when (error) {
      SpeechRecognizer.ERROR_NO_MATCH, SpeechRecognizer.ERROR_SPEECH_TIMEOUT ->
        // A pause in the middle. Nothing at all was said when there are no words yet.
        if (finishing || words().isEmpty()) end(if (finishing) null else "Nothing was heard. Try again.") else goOn()
      SpeechRecognizer.ERROR_LANGUAGE_NOT_SUPPORTED, SpeechRecognizer.ERROR_LANGUAGE_UNAVAILABLE ->
        end("This phone hasn't downloaded its language for speech yet. You can do that in its settings, under on-device recognition.")
      SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> end("Misty can't use the microphone. Allow it in this phone's settings, then try again.")
      else -> end(if (words().isEmpty()) "Dictation stopped. Try again." else null)
    }
  }

  override fun onReadyForSpeech(params: Bundle?) = Unit
  override fun onBeginningOfSpeech() = Unit
  override fun onRmsChanged(rmsdB: Float) = Unit
  override fun onBufferReceived(buffer: ByteArray?) = Unit
  override fun onEndOfSpeech() = Unit
  override fun onEvent(eventType: Int, params: Bundle?) = Unit
}
