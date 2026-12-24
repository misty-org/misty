package com.mistysys.folders

import android.system.ErrnoException
import android.system.OsConstants
import expo.modules.kotlin.exception.CodedException
import java.io.FileNotFoundException

/** Why something didn't happen. JavaScript turns the code into a sentence; `ios/OpenFolder.swift` says what each means. */
internal class FolderProblem(code: String, cause: Throwable? = null) : CodedException(code, "Folders: $code", cause)

internal fun coded(error: Throwable): FolderProblem {
  if (error is FolderProblem) return error
  var cause: Throwable? = error
  while (cause != null) {
    if (cause is ErrnoException) {
      val code = when (cause.errno) {
        OsConstants.ENOENT -> "gone"
        OsConstants.EACCES, OsConstants.EPERM -> "closed"
        OsConstants.ENOSPC, OsConstants.EDQUOT -> "full"
        OsConstants.EROFS -> "read_only"
        else -> "failed"
      }
      return FolderProblem(code, error)
    }
    cause = cause.cause
  }
  return FolderProblem(
    when (error) {
      is FileNotFoundException -> "gone"
      is SecurityException -> "closed"
      else -> "failed"
    },
    error,
  )
}

/** Work a person can follow and stop. */
internal class Job(private val told: (Double) -> Unit = {}) {
  @Volatile
  var stopped = false
    private set
  private var last = 0.0

  fun stop() {
    stopped = true
  }

  fun check() {
    if (stopped) throw FolderProblem("stopped")
  }

  /** How much is done, from 0 to 1. Steps too small to see aren't passed on. */
  fun reached(part: Double) {
    if (part - last < 0.01) return
    last = part
    told(part)
  }
}
