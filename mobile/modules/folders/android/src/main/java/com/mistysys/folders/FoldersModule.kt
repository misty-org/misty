package com.mistysys.folders

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.MediaStore
import expo.modules.kotlin.Promise
import expo.modules.kotlin.functions.Queues
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import expo.modules.kotlin.records.Field
import expo.modules.kotlin.records.Record
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.asCoroutineDispatcher
import java.io.File
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

/** Something that a move has copied, as it was then. */
internal class CopiedItem : Record {
  @Field val path: String = ""
  @Field val folder: Boolean = false
  @Field val size: Double = 0.0
  @Field val modifiedAt: Double = 0.0
}

/** Gives Files the folders on this phone, and Android's own folder picker. Problems leave here as a code. */
class FoldersModule : Module() {
  private val context: Context get() = requireNotNull(appContext.reactContext).applicationContext
  private val kept by lazy { KeptFolders(context) }
  private val jobs = ConcurrentHashMap<String, Job>()
  private val threads = Executors.newFixedThreadPool(4).asCoroutineDispatcher()
  private val queue = CoroutineScope(SupervisorJob() + threads)
  private var picking: Promise? = null

  override fun definition() = ModuleDefinition {
    Name("MistyFolders")
    Events("progress")

    AsyncFunction("folders") { kept.all() }.runOnQueue(queue)
    AsyncFunction("forget") { id: String -> kept.forget(id) }.runOnQueue(queue)
    AsyncFunction("pick") { promise: Promise ->
      val shown = appContext.currentActivity ?: throw FolderProblem("failed")
      picking?.resolve(null)
      picking = promise
      try {
        @Suppress("DEPRECATION")
        shown.startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).addFlags(KeptFolders.ACCESS or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION), PICK)
      } catch (error: android.content.ActivityNotFoundException) {
        picking = null
        throw FolderProblem("failed", error)
      }
    }.runOnQueue(Queues.MAIN)
    OnActivityResult { _, (requestCode, resultCode, data) ->
      if (requestCode == PICK) {
        val waiting = picking
        picking = null
        val folder = data?.data?.takeIf { resultCode == Activity.RESULT_OK }
        try {
          if (folder != null) kept.keep(folder)
          waiting?.resolve(null)
        } catch (error: Exception) {
          waiting?.reject(coded(error))
        }
      }
    }

    AsyncFunction("list") { id: String, path: String, hidden: Boolean -> open(id) { it.list(path, hidden) } }.runOnQueue(queue)
    AsyncFunction("createFolder") { id: String, into: String, name: String -> open(id) { it.createFolder(into, name) } }.runOnQueue(queue)
    AsyncFunction("rename") { id: String, path: String, name: String -> open(id) { it.rename(path, name) } }.runOnQueue(queue)
    AsyncFunction("remove") { id: String, path: String -> open(id) { it.remove(path) } }.runOnQueue(queue)
    AsyncFunction("removeCopied") { id: String, path: String, items: List<CopiedItem>, toId: String?, landed: String ->
      val copied = items.associate { it.path to Copied(it.folder, it.size.toLong(), it.modifiedAt) }
      open(id) { it.remove(path, copied, toId?.let(kept::open), landed) }
    }.runOnQueue(queue)
    AsyncFunction("lies") { id: String, path: String, toId: String, into: String -> open(id) { it.lies(path, kept.open(toId), into) } }.runOnQueue(queue)
    AsyncFunction("move") { id: String, path: String, into: String -> open(id) { it.move(path, into) } }.runOnQueue(queue)
    AsyncFunction("copy") { id: String, path: String, into: String -> open(id) { it.copy(path, into) } }.runOnQueue(queue)
    AsyncFunction("add") { id: String, uri: String, name: String, into: String, job: String ->
      follow(job) { now -> open(id) { it.add(fileAt(uri), name, into, now) } }
    }.runOnQueue(queue)
    AsyncFunction("moveOver") { id: String, path: String, old: String, size: Double, modifiedAt: Double ->
      open(id) { it.moveOver(path, Old(old, size.toLong(), modifiedAt)) }
    }.runOnQueue(queue)
    AsyncFunction("copyOver") { id: String, path: String, old: String, size: Double, modifiedAt: Double ->
      open(id) { it.copyOver(path, Old(old, size.toLong(), modifiedAt)) }
    }.runOnQueue(queue)
    AsyncFunction("addOver") { id: String, uri: String, old: String, size: Double, modifiedAt: Double, job: String ->
      follow(job) { now -> open(id) { it.addOver(fileAt(uri), Old(old, size.toLong(), modifiedAt), now) } }
    }.runOnQueue(queue)
    AsyncFunction("save") { id: String, path: String, uri: String, size: Double, modifiedAt: Double ->
      open(id) { it.save(path, fileAt(uri), size.toLong(), modifiedAt) }
    }.runOnQueue(queue)

    AsyncFunction("bring") { id: String, path: String, job: String ->
      follow(job) { now ->
        val place = placeFor(path.substringAfterLast('/'))
        val item = whole(place) { open(id) { it.bring(path, place, now) } }
        mapOf("uri" to Uri.fromFile(place).toString(), "size" to item.size.toDouble(), "modifiedAt" to item.modifiedAt.toDouble())
      }
    }.runOnQueue(queue)
    AsyncFunction("thumbnail") { id: String, path: String, size: Double ->
      val picture = open(id) { it.thumbnail(path, size.toInt()) } ?: throw FolderProblem("failed")
      val place = placeFor("small.png")
      place.outputStream().use { picture.compress(Bitmap.CompressFormat.PNG, 100, it) }
      Uri.fromFile(place).toString()
    }.runOnQueue(queue)

    /** `part` says that the copy lacks something the original has: Android leaves out where it was taken. */
    AsyncFunction("bringPhoto") { id: String, name: String, job: String ->
      follow(job) { now ->
        val photo = Uri.parse(id)
        val place = placeFor(name)
        val whole = whole(place) {
          val resolver = context.contentResolver
          val original = if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) photo else runCatching { MediaStore.setRequireOriginal(photo) }.getOrDefault(photo)
          val opened = runCatching { resolver.openInputStream(original) }.getOrNull()
          val from = opened ?: resolver.openInputStream(photo) ?: throw FolderProblem("gone")
          val size = resolver.openAssetFileDescriptor(photo, "r")?.use { it.length } ?: 0
          from.use { input -> place.outputStream().use { OpenFolder.pour(input, it, size, now) } }
          opened != null
        }
        mapOf("uri" to Uri.fromFile(place).toString(), "part" to !whole)
      }
    }.runOnQueue(queue)

    Function("stop") { job: String -> jobs[job]?.stop() }
    OnDestroy { threads.close() }
  }

  private fun <T> open(id: String, work: (OpenFolder) -> T): T = try {
    work(kept.open(id))
  } catch (error: Exception) {
    throw coded(error)
  }

  private fun <T> follow(id: String, work: (Job) -> T): T {
    val job = Job { part -> sendEvent("progress", mapOf("job" to id, "part" to part)) }
    jobs[id] = job
    try {
      return work(job)
    } catch (error: Exception) {
      throw if (job.stopped) FolderProblem("stopped") else coded(error)
    } finally {
      jobs.remove(id)
    }
  }

  private fun fileAt(uri: String) = File(Uri.parse(uri).path ?: throw FolderProblem("gone"))

  /** Where contents brought to this phone wait to be shown. */
  private fun placeFor(name: String): File {
    val folder = File(context.cacheDir, "files")
    if (!emptied) folder.deleteRecursively()
    emptied = true
    return File(folder, UUID.randomUUID().toString()).apply { mkdirs() }.resolve(name)
  }

  private fun <T> whole(place: File, work: () -> T): T = try {
    work()
  } catch (error: Throwable) {
    place.delete()
    throw error
  }

  private companion object {
    const val PICK = 7302
    /** It is emptied the first time it is used after a start. */
    var emptied = false
  }
}
