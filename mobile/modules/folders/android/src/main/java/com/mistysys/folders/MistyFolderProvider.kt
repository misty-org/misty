package com.mistysys.folders

import android.database.MatrixCursor
import android.os.CancellationSignal
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Root
import android.provider.DocumentsProvider
import java.io.File
import java.io.FileNotFoundException

/** Misty's own folder in Android's Files app, as iOS shows it in its own. A document's ID is its path in that folder. */
class MistyFolderProvider : DocumentsProvider() {
  private val base get() = KeptFolders.own(requireNotNull(context)).canonicalFile

  override fun onCreate() = true

  override fun queryRoots(columns: Array<out String>?) = MatrixCursor(columns ?: roots).apply {
    val app = requireNotNull(context)
    newRow()
      .add(Root.COLUMN_ROOT_ID, "misty")
      .add(Root.COLUMN_DOCUMENT_ID, "/")
      .add(Root.COLUMN_TITLE, app.applicationInfo.loadLabel(app.packageManager))
      .add(Root.COLUMN_ICON, app.applicationInfo.icon)
      .add(Root.COLUMN_FLAGS, Root.FLAG_LOCAL_ONLY or Root.FLAG_SUPPORTS_CREATE or Root.FLAG_SUPPORTS_IS_CHILD)
  }

  override fun queryDocument(id: String, columns: Array<out String>?) = MatrixCursor(columns ?: documents).apply { add(this, fileAt(id)) }

  override fun queryChildDocuments(id: String, columns: Array<out String>?, order: String?) = MatrixCursor(columns ?: documents).apply {
    val folder = fileAt(id)
    folder.listFiles().orEmpty().filter { !it.name.startsWith(".") && isIn(it) }.forEach { add(this, it) }
    setNotificationUri(requireNotNull(context).contentResolver, DocumentsContract.buildChildDocumentsUri(KeptFolders.authority(requireNotNull(context)), id))
  }

  override fun openDocument(id: String, mode: String, signal: CancellationSignal?): ParcelFileDescriptor =
    ParcelFileDescriptor.open(fileAt(id), ParcelFileDescriptor.parseMode(mode))

  override fun createDocument(id: String, type: String, name: String): String {
    val folder = fileAt(id)
    val made = File(folder, free(folder, name))
    if (!(if (type == Document.MIME_TYPE_DIR) made.mkdir() else made.createNewFile())) throw FileNotFoundException("It couldn't be made")
    changed(folder)
    return idOf(made)
  }

  override fun renameDocument(id: String, name: String): String {
    val file = inside(id)
    val named = File(file.parentFile, if (name == file.name) name else free(file.parentFile!!, name))
    if (!file.renameTo(named)) throw FileNotFoundException("It couldn't be renamed")
    changed(named.parentFile!!)
    return idOf(named)
  }

  override fun deleteDocument(id: String) {
    val file = inside(id)
    if (!file.deleteRecursively()) throw FileNotFoundException("It couldn't be deleted")
    changed(file.parentFile!!)
  }

  override fun isChildDocument(folder: String, id: String) =
    runCatching { fileAt(id).path.startsWith(fileAt(folder).path + "/") }.getOrDefault(false)

  /** Never outside the folder, whatever another app asks for. */
  private fun fileAt(id: String): File {
    val file = File(base, id).canonicalFile
    if (!isIn(file) || !file.exists()) throw FileNotFoundException("No such item")
    return file
  }

  private fun inside(id: String) = fileAt(id).also { if (it == base) throw FileNotFoundException("The folder itself stays") }
  private fun isIn(file: File) = file.canonicalFile.let { it == base || it.path.startsWith(base.path + "/") }
  private fun idOf(file: File) = file.path.removePrefix(base.path).ifEmpty { "/" }

  private fun free(folder: File, name: String): String {
    if (name.isEmpty() || name.startsWith(".") || name.contains('/')) throw FileNotFoundException("This name can't be used")
    return OpenFolder.names(name).first { !File(folder, it).exists() }
  }

  private fun changed(folder: File) {
    val app = requireNotNull(context)
    app.contentResolver.notifyChange(DocumentsContract.buildChildDocumentsUri(KeptFolders.authority(app), idOf(folder)), null)
  }

  private fun add(to: MatrixCursor, file: File) {
    val folder = file.isDirectory
    val own = Document.FLAG_SUPPORTS_DELETE or Document.FLAG_SUPPORTS_RENAME
    to.newRow()
      .add(Document.COLUMN_DOCUMENT_ID, idOf(file))
      .add(Document.COLUMN_DISPLAY_NAME, file.name)
      .add(Document.COLUMN_MIME_TYPE, if (folder) Document.MIME_TYPE_DIR else typeOf(file.name))
      .add(Document.COLUMN_SIZE, if (folder) null else file.length())
      .add(Document.COLUMN_LAST_MODIFIED, file.lastModified())
      .add(Document.COLUMN_FLAGS, (if (folder) Document.FLAG_DIR_SUPPORTS_CREATE else Document.FLAG_SUPPORTS_WRITE) or (if (file == base) 0 else own))
  }

  private companion object {
    val roots = arrayOf(Root.COLUMN_ROOT_ID, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_TITLE, Root.COLUMN_ICON, Root.COLUMN_FLAGS)
    val documents = arrayOf(
      Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE,
      Document.COLUMN_LAST_MODIFIED, Document.COLUMN_FLAGS,
    )
  }
}
