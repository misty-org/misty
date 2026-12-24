package com.mistysys.folders

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.DocumentsContract
import java.io.File
import java.util.concurrent.ConcurrentHashMap

/** Folders from other apps that a person added. Android opens one again for as long as Misty holds on to its permission. */
internal class KeptFolders(private val context: Context) {
  private val settings = context.getSharedPreferences("misty.folders", Context.MODE_PRIVATE)
  private val opened = ConcurrentHashMap<String, OpenFolder>()

  /** In the order they were added. */
  fun all() = settings.all.keys.filter { it.startsWith(NAME) }.sorted().map { mapOf("id" to it.drop(NAME.length), "name" to settings.getString(it, "")) }

  /** Keeps a folder that was picked now. Picking one again also mends one that stopped opening. */
  fun keep(folder: Uri) {
    if (folder.authority == authority(context)) throw FolderProblem("own")
    context.contentResolver.takePersistableUriPermission(folder, ACCESS)
    val known = settings.all.entries.firstOrNull { it.key.startsWith(TREE) && it.value == folder.toString() }?.key?.drop(TREE.length)
    val id = known ?: System.currentTimeMillis().toString()
    opened.remove(id)
    val name = PickedDisk(context, folder).root().name.ifEmpty { DocumentsContract.getTreeDocumentId(folder).substringAfterLast(':').substringAfterLast('/') }
    settings.edit().putString(NAME + id, name.ifEmpty { "Folder" }).putString(TREE + id, folder.toString()).apply()
  }

  fun forget(id: String) {
    settings.getString(TREE + id, null)?.let { runCatching { context.contentResolver.releasePersistableUriPermission(Uri.parse(it), ACCESS) } }
    opened.remove(id)
    settings.edit().remove(NAME + id).remove(TREE + id).apply()
  }

  fun open(id: String): OpenFolder {
    if (id == MISTY) {
      own(context)
      return opened.getOrPut(id) { OpenFolder(OwnDisk(own(context))) }
    }
    val tree = settings.getString(TREE + id, null)?.let(Uri::parse) ?: throw FolderProblem("folder")
    if (context.contentResolver.persistedUriPermissions.none { it.uri == tree && it.isReadPermission }) throw FolderProblem("folder")
    return opened.getOrPut(id) { OpenFolder(PickedDisk(context, tree)) }
  }

  companion object {
    const val ACCESS = Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION
    private const val MISTY = "misty"
    private const val NAME = "name."
    private const val TREE = "tree."

    fun authority(context: Context) = "${context.packageName}.folder"

    /** Misty's own folder. Android's Files app shows it through `MistyFolderProvider`. */
    fun own(context: Context) = File(context.filesDir, "Misty").apply { mkdirs() }
  }
}
