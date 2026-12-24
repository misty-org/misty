package com.mistysys.keyboard

import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class KeyboardModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("MistyKeyboard")

    /** Brings the keyboard back to the field that has focus. Android leaves it hidden once someone hid it. */
    AsyncFunction("show") {
      show(10)
    }.runOnQueue(Queues.MAIN)

    /** Has the keyboard forget the word it is writing and read the field again. */
    AsyncFunction("restart") {
      (appContext.currentActivity?.currentFocus as? EditText)?.let { field ->
        // React Native gives the field its new words as the next frame starts.
        field.postOnAnimation { field.context.getSystemService(InputMethodManager::class.java)?.restartInput(field) }
      }
      Unit
    }.runOnQueue(Queues.MAIN)
  }

  /** A page that was only just given focus takes typing a moment later. Android refuses until then. */
  private fun show(tries: Int) {
    val window = appContext.currentActivity?.window?.decorView ?: return
    val keyboard = window.context.getSystemService(InputMethodManager::class.java) ?: return
    val field = window.findFocus()
    if (field != null && keyboard.isAcceptingText && keyboard.showSoftInput(field, 0) || tries == 0) return
    window.postDelayed({ show(tries - 1) }, 50)
  }
}
