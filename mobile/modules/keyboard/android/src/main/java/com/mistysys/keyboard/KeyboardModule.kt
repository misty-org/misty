package com.mistysys.keyboard

import android.view.inputmethod.InputMethodManager
import android.widget.EditText
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition

class KeyboardModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("MistyKeyboard")

    /** Has the keyboard forget the word it is writing and read the field again. */
    AsyncFunction("restart") {
      (appContext.currentActivity?.currentFocus as? EditText)?.let { field ->
        // React Native gives the field its new words as the next frame starts.
        field.postOnAnimation { field.context.getSystemService(InputMethodManager::class.java)?.restartInput(field) }
      }
      Unit
    }.runOnQueue(Queues.MAIN)
  }
}
