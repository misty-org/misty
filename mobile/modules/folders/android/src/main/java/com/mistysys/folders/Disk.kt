package com.mistysys.folders

import android.content.ContentResolver
import android.content.Context
import android.database.Cursor
import android.graphics.Bitmap
import android.graphics.Point
import android.media.ThumbnailUtils
import android.net.Uri
import android.os.Build
import android.os.CancellationSignal
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.system.Os
import android.system.OsConstants
import android.util.Size
import android.webkit.MimeTypeMap
import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.util.concurrent.ConcurrentHashMap

/** One item as it is now. `id` is what the place it lies in knows it by, whatever path led to it. */
internal class Item(
  val id: String,
  val name: String,
  val folder: Boolean,
  val size: Long,
  val modifiedAt: Long,
  val readOnly: Boolean,
  /** A link, or something without contents of its own, which can't be opened or copied. */
  val sealed: Boolean = false,
) {
  val hidden get() = sealed || name.startsWith(".")
}

/** The steps that a folder of Misty's own and one of another app both know. What must never go wrong is in `OpenFolder`. */
internal interface Disk {
  /** Contents can only be put in place of others in the same item, because its place knows it by more than its name. */
  val keepsItems: Boolean
  fun root(): Item
  fun items(folder: Item): List<Item>
  /** The item as it is now, or nothing when it is gone. */
  fun now(item: Item): Item?
  fun make(folder: Item, name: String, asFolder: Boolean): Item
  /** Never replaces: it fails when the name is taken. */
  fun rename(item: Item, folder: Item, name: String): Item
  fun move(item: Item, from: Item, into: Item): Item
  fun remove(item: Item, from: Item)
  fun read(item: Item): InputStream
  fun write(item: Item): OutputStream
  fun date(item: Item, modifiedAt: Long)
  fun thumbnail(item: Item, size: Int): Bitmap?
}

/** Misty's own folder. Only this app writes there. */
internal class OwnDisk(private val base: File) : Disk {
  override val keepsItems = false
  override fun root() = item(base) ?: throw FolderProblem("folder")
  override fun items(folder: Item) = (File(folder.id).listFiles() ?: throw FolderProblem("closed")).mapNotNull(::item)
  override fun now(item: Item) = item(File(item.id))

  override fun make(folder: Item, name: String, asFolder: Boolean): Item {
    val file = File(folder.id, name)
    if (!(if (asFolder) file.mkdir() else file.createNewFile())) throw FolderProblem("failed")
    return item(file)!!
  }

  override fun rename(item: Item, folder: Item, name: String) = put(File(item.id), File(folder.id, name))
  override fun move(item: Item, from: Item, into: Item) = put(File(item.id), File(into.id, item.name))

  private fun put(from: File, to: File): Item {
    if (item(to) != null) throw FolderProblem("failed")
    Os.rename(from.path, to.path)
    return item(to)!!
  }

  override fun remove(item: Item, from: Item) {
    // Inside out, and a link is removed itself, never what it leads to.
    if (item.folder) items(item).forEach { remove(it, item) }
    Os.remove(item.id)
  }

  override fun read(item: Item) = File(item.id).inputStream()
  override fun write(item: Item) = File(item.id).outputStream()
  override fun date(item: Item, modifiedAt: Long) {
    File(item.id).setLastModified(modifiedAt)
  }

  override fun thumbnail(item: Item, size: Int): Bitmap? {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return null
    val (file, wanted) = File(item.id) to Size(size, size)
    val type = typeOf(item.name)
    return when {
      type.startsWith("image/") -> ThumbnailUtils.createImageThumbnail(file, wanted, null)
      type.startsWith("video/") -> ThumbnailUtils.createVideoThumbnail(file, wanted, null)
      type.startsWith("audio/") -> ThumbnailUtils.createAudioThumbnail(file, wanted, null)
      else -> null
    }
  }

  private fun item(file: File): Item? {
    val facts = runCatching { Os.lstat(file.path) }.getOrNull() ?: return null
    val folder = OsConstants.S_ISDIR(facts.st_mode)
    return Item(file.path, file.name, folder, if (folder) 0 else facts.st_size, file.lastModified(), !file.canWrite(), !folder && !OsConstants.S_ISREG(facts.st_mode))
  }
}

/** A folder of another app or a card, through Android's documents. */
internal class PickedDisk(context: Context, private val tree: Uri) : Disk {
  private val resolver: ContentResolver = context.contentResolver
  private val onDrive = tree.authority == "com.android.externalstorage.documents"
  private val flags = ConcurrentHashMap<String, Int>()

  // Elsewhere, such as in Google Drive, a file is more than its name: it is shared, and has older versions.
  override val keepsItems = !onDrive

  private fun uri(id: String) = DocumentsContract.buildDocumentUriUsingTree(tree, id)
  private fun can(item: Item, flag: Int) = (flags[item.id] ?: 0) and flag != 0

  override fun root() = one(uri(DocumentsContract.getTreeDocumentId(tree))) ?: throw FolderProblem("folder")
  override fun now(item: Item) = one(uri(item.id))
  override fun items(folder: Item) = ask(DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder.id)) { all ->
    buildList<Item> { while (all.moveToNext()) add(item(all)) }
  } ?: throw FolderProblem("offline")

  override fun make(folder: Item, name: String, asFolder: Boolean): Item {
    if (!can(folder, Document.FLAG_DIR_SUPPORTS_CREATE)) throw FolderProblem("read_only")
    // A place that keeps items goes by this type for good, so it is the one the file will have when it is named.
    val made = DocumentsContract.createDocument(resolver, uri(folder.id), if (asFolder) Document.MIME_TYPE_DIR else typeOf(name), name)
    return made?.let(::one) ?: throw FolderProblem("failed")
  }

  override fun rename(item: Item, folder: Item, name: String): Item {
    // Nothing means that the document kept its address.
    val named = DocumentsContract.renameDocument(resolver, uri(item.id), name) ?: uri(item.id)
    return one(named) ?: throw FolderProblem("failed")
  }

  override fun move(item: Item, from: Item, into: Item): Item {
    if (!can(item, Document.FLAG_SUPPORTS_MOVE)) throw FolderProblem("unmoved")
    return DocumentsContract.moveDocument(resolver, uri(item.id), uri(from.id), uri(into.id))?.let(::one) ?: throw FolderProblem("failed")
  }

  override fun remove(item: Item, from: Item) {
    val gone = when {
      can(item, Document.FLAG_SUPPORTS_DELETE) -> DocumentsContract.deleteDocument(resolver, uri(item.id))
      can(item, Document.FLAG_SUPPORTS_REMOVE) -> DocumentsContract.removeDocument(resolver, uri(item.id), uri(from.id))
      else -> throw FolderProblem("read_only")
    }
    if (!gone) throw FolderProblem("failed")
  }

  override fun read(item: Item) = resolver.openInputStream(uri(item.id)) ?: throw FolderProblem("offline")
  override fun write(item: Item) = resolver.openOutputStream(uri(item.id), "wt") ?: throw FolderProblem("closed")
  // Android has no way to say it.
  override fun date(item: Item, modifiedAt: Long) = Unit

  override fun thumbnail(item: Item, size: Int): Bitmap? =
    if (can(item, Document.FLAG_SUPPORTS_THUMBNAIL)) DocumentsContract.getDocumentThumbnail(resolver, uri(item.id), Point(size, size), CancellationSignal()) else null

  private fun one(uri: Uri) = try {
    ask(uri) { if (it.moveToFirst()) item(it) else null }
  } catch (_: java.io.FileNotFoundException) {
    null
  } catch (_: IllegalArgumentException) {
    // How most of them say that there is no such document.
    null
  }

  private fun <T> ask(uri: Uri, read: (Cursor) -> T?): T? = resolver.query(uri, columns, null, null, null)?.use(read)

  private fun item(at: Cursor): Item {
    val (id, type, can) = Triple(at.getString(0), at.getString(2).orEmpty(), at.getInt(5))
    flags[id] = can
    val folder = type == Document.MIME_TYPE_DIR
    val open = if (folder) Document.FLAG_DIR_SUPPORTS_CREATE else Document.FLAG_SUPPORTS_WRITE
    val virtual = Build.VERSION.SDK_INT >= Build.VERSION_CODES.N && can and Document.FLAG_VIRTUAL_DOCUMENT != 0
    return Item(id, at.getString(1).orEmpty(), folder, if (folder) 0 else at.getLong(3), at.getLong(4), can and open == 0, virtual)
  }

  private companion object {
    val columns = arrayOf(
      Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE,
      Document.COLUMN_LAST_MODIFIED, Document.COLUMN_FLAGS,
    )
  }
}

internal fun typeOf(name: String) =
  MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"
