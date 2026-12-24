package com.mistysys.folders

import java.io.File
import java.io.InputStream
import java.io.OutputStream
import java.util.UUID
import java.util.concurrent.ConcurrentHashMap

/** What a new item takes the place of, as it was when the person said so. */
internal class Old(val path: String, val size: Long, val modifiedAt: Double)

/** What an item was when it was copied to another place. */
internal class Copied(val folder: Boolean, val size: Long, val modifiedAt: Double)

/**
 * A folder while Misty may use it. Paths in it start with a slash, which is the folder itself. It keeps the promises of
 * `ios/OpenFolder.swift`: nothing is replaced unasked, and nothing is left half done.
 */
internal class OpenFolder(private val disk: Disk) {
  /** An item with where it lies, because Android doesn't say what an item lies in. */
  private class Found(val path: String, val item: Item, val above: Found?)

  /** Where things were when they were last listed, so a picture of each doesn't list the folder again. */
  private val seen = ConcurrentHashMap<String, Item>()

  fun list(path: String, hidden: Boolean): List<Map<String, Any>> {
    val folder = find(path)
    val inside = if (path == "/") "" else path
    return disk.items(folder.item).mapNotNull { item ->
      val place = "$inside/${item.name}"
      seen[place] = item
      if (!item.hidden) told(item, place) else if (hidden && !isHalf(item)) told(item, place) + mapOf("readOnly" to true, "hidden" to true) else null
    }
  }

  fun createFolder(into: String, name: String): Map<String, Any> = alone {
    val folder = find(into)
    val free = names(name).first { free(folder, it) }
    told(disk.make(folder.item, free, true), folder)
  }

  fun rename(path: String, name: String): Map<String, Any> = alone {
    val found = changeable(path)
    if (found.item.name == name) told(found.item, path) else told(settle(found, found.above!!, name), found.above)
  }

  fun remove(path: String) = alone {
    val found = changeable(path)
    disk.remove(found.item, found.above!!.item)
    forget(path)
  }

  /**
   * Removes an item that was copied to another place, but only while all that is in it now was copied as it is now. If
   * not, nothing is removed, and it answers with how many things keep it here.
   */
  fun remove(path: String, copied: Map<String, Copied>, other: OpenFolder?, landed: String): Int = alone {
    val found = changeable(path)
    if (other != null) {
      val copy = runCatching { other.find(landed) }.getOrNull() ?: throw FolderProblem("uncopied")
      if (holds(found, other, copy)) throw FolderProblem("into_itself")
    }
    val left = left(found.item, path, copied)
    if (left == 0) disk.remove(found.item, found.above!!.item)
    left
  }

  /** "inside" when the folder is the item or somewhere in it, "beside" when the item is in it already. */
  fun lies(path: String, other: OpenFolder, into: String): String {
    val (found, folder) = find(path) to other.find(into)
    return if (holds(found, other, folder)) "inside" else if (found.above?.item?.id == folder.item.id) "beside" else ""
  }

  fun move(path: String, into: String) = alone {
    val (found, folder) = changeable(path) to find(into)
    if (holds(found, this, folder)) throw FolderProblem("into_itself")
    settle(found, folder, found.item.name)
    forget(path)
  }

  fun moveOver(path: String, old: Old): Map<String, Any> = alone {
    val found = changeable(path)
    swap(found, old).also { forget(path) }
  }

  fun copy(path: String, into: String) = alone {
    val (found, folder) = find(path) to find(into)
    if (holds(found, this, folder)) throw FolderProblem("into_itself")
    bring(folder, found.item.name, { copy(found.item, folder.item, it, Job()) }) { settle(it, folder, found.item.name) }
    Unit
  }

  fun copyOver(path: String, old: Old) = alone {
    val (found, place) = find(path) to find(old.path)
    val folder = place.above ?: throw FolderProblem("closed")
    apart(found, place)
    bring(folder, found.item.name, { copy(found.item, folder.item, it, Job()) }) { swap(it, old) }
    Unit
  }

  fun add(file: File, name: String, into: String, job: Job): Map<String, Any> = alone {
    val folder = find(into)
    bring(folder, name, { fill(file, folder.item, it, job) }) { told(settle(it, folder, name), folder) }
  }

  fun addOver(file: File, old: Old, job: Job): Map<String, Any> = alone {
    val folder = find(parent(old.path))
    bring(folder, old.path.substringAfterLast('/'), { fill(file, folder.item, it, job) }) { swap(it, old) }
  }

  /** Puts new contents in a file, only if it is still the size and age it was when it was opened. */
  fun save(path: String, file: File, size: Long, modifiedAt: Double): Map<String, Any> = alone {
    val old = Old(path, size, modifiedAt)
    val folder = find(parent(path))
    if (!disk.keepsItems) return@alone bring(folder, path.substringAfterLast('/'), { fill(file, folder.item, it, Job()) }) { swap(it, old) }
    val found = changeable(path)
    same(found.item, old)
    disk.write(found.item).use { to -> file.inputStream().use { it.copyTo(to) } }
    told(disk.now(found.item) ?: throw FolderProblem("gone"), path)
  }

  /** Copies a file out to `to`, and answers with what the file was when that began. */
  fun bring(path: String, to: File, job: Job): Item {
    val item = find(path).item
    if (item.folder) throw FolderProblem("failed")
    disk.read(item).use { from -> to.outputStream().use { pour(from, it, item.size, job) } }
    return item
  }

  fun thumbnail(path: String, size: Int) = disk.thumbnail(find(path).item, size)

  // Never replacing unasked, never leaving a half

  /** Makes a copy under a hidden name and lets `land` put it in place once it is whole. */
  private fun <T> bring(folder: Found, name: String, make: (String) -> Item, land: (Found) -> T): T {
    tidy(folder)
    // It ends like the file will, because some places go by that.
    val ending = name.substringAfterLast('.', "").let { if (it.isEmpty() || it.length > 10) "" else ".$it" }
    val half = "$HALF${UUID.randomUUID()}.tmp$ending"
    try {
      return land(Found("${folder.path.trimEnd('/')}/$half", make(half), folder))
    } finally {
      // Once it landed, nothing has this name any more.
      runCatching { disk.items(folder.item).firstOrNull { it.name == half }?.let { disk.remove(it, folder.item) } }
    }
  }

  private fun fill(file: File, into: Item, name: String, job: Job): Item {
    val made = disk.make(into, name, false)
    try {
      disk.write(made).use { to -> file.inputStream().use { pour(it, to, file.length(), job) } }
    } catch (error: Throwable) {
      runCatching { disk.remove(made, into) }
      throw error
    }
    return disk.now(made) ?: throw FolderProblem("failed")
  }

  private fun copy(item: Item, into: Item, name: String, job: Job): Item {
    if (item.sealed) throw FolderProblem("link")
    val made = disk.make(into, name, item.folder)
    try {
      if (item.folder) disk.items(item).filter { !isHalf(it) }.forEach { copy(it, made, it.name, job) }
      else disk.write(made).use { to -> disk.read(item).use { pour(it, to, item.size, job) } }
    } catch (error: Throwable) {
      runCatching { disk.remove(made, into) }
      throw error
    }
    disk.date(made, item.modifiedAt)
    return disk.now(made) ?: throw FolderProblem("failed")
  }

  /** Moves an item to the name asked for or, where that is taken, the next one with a number. */
  private fun settle(found: Found, folder: Found, name: String): Item {
    if (name.isEmpty() || name.startsWith(".") || name.contains('/')) throw FolderProblem("failed")
    val here = found.above!!.item.id == folder.item.id
    if (here && found.item.name == name) return found.item
    val name = names(name).first { free(folder, it, found.item.id) }
    if (here) return disk.rename(found.item, folder.item, name)
    // Under a hidden name on the way, so it never meets something of its own name in either folder.
    val half = "$MOVING${UUID.randomUUID()}-${found.item.name}"
    val under = disk.rename(found.item, found.above.item, half)
    try {
      return disk.rename(disk.move(under, found.above.item, folder.item), folder.item, name)
    } catch (error: Throwable) {
      disk.now(under)?.let { still -> runCatching { disk.rename(still, found.above.item, found.item.name) } }
      if ((error as? FolderProblem)?.code != "unmoved") throw error
    }
    // This place can't move things, so it is copied, and only then removed.
    val back = disk.now(found.item) ?: throw FolderProblem("failed")
    val landed = bring(folder, found.item.name, { copy(back, folder.item, it, Job()) }) { settle(it, folder, name) }
    disk.remove(back, found.above.item)
    return landed
  }

  /**
   * Puts an item that is whole in the place of another one. The old one waits under a hidden name until that has
   * worked, and comes back if it didn't. It refuses once the old one isn't what the person was asked about.
   */
  private fun swap(found: Found, old: Old): Map<String, Any> {
    val folder = find(parent(old.path))
    val name = old.path.substringAfterLast('/')
    val place = runCatching { find(old.path) }.getOrNull() ?: return told(settle(found, folder, name), folder)
    apart(found, place)
    if (place.item.folder != found.item.folder) throw FolderProblem("changed")
    same(place.item, old)
    val aside = disk.rename(place.item, folder.item, "$OLD${UUID.randomUUID()}-$name")
    val landed = try {
      settle(found, folder, name)
    } catch (error: Throwable) {
      disk.rename(aside, folder.item, name)
      throw error
    }
    disk.remove(aside, folder.item)
    return told(landed, folder)
  }

  private fun same(item: Item, old: Old) {
    val now = disk.now(item) ?: throw FolderProblem("gone")
    if (now.size != old.size || now.modifiedAt.toDouble() != old.modifiedAt) throw FolderProblem("changed")
  }

  /** Neither may hold the other, or what is copied would go away with what it replaces. */
  private fun apart(one: Found, other: Found) {
    if (holds(one, this, other) || holds(other, this, one)) throw FolderProblem("failed")
  }

  /** Puts right what was cut off because Misty was closed in the middle: halves go, and what waited aside comes back. */
  private fun tidy(folder: Found) {
    for (item in runCatching { disk.items(folder.item) }.getOrDefault(emptyList())) {
      val before = listOf(OLD, MOVING).firstOrNull { item.name.startsWith(it) }
      if (before != null) {
        val name = item.name.drop(before.length + 37)
        if (before == MOVING || free(folder, name)) runCatching { disk.rename(item, folder.item, names(name).first { free(folder, it) }) }
        else runCatching { disk.remove(item, folder.item) }
      } else if (item.name.startsWith(HALF) && item.modifiedAt < System.currentTimeMillis() - 86_400_000) {
        runCatching { disk.remove(item, folder.item) }
      }
    }
  }

  private fun isHalf(item: Item) = listOf(HALF, OLD, MOVING).any { item.name.startsWith(it) }

  /** Whether nothing else has a name. Cards and shared storage take "notes" and "Notes" for one. */
  private fun free(folder: Found, name: String, except: String? = null) =
    disk.items(folder.item).none { it.name.equals(name, ignoreCase = true) && it.id != except }

  private fun left(item: Item, path: String, copied: Map<String, Copied>): Int {
    val was = copied[path]
    if (!item.folder) return if (was != null && !was.folder && !item.sealed && item.size == was.size && item.modifiedAt.toDouble() == was.modifiedAt) 0 else 1
    if (was == null || !was.folder) return 1
    return disk.items(item).filter { !isHalf(it) && it.name.lowercase() !in leavings }.sumOf { left(it, "$path/${it.name}", copied) }
  }

  // What is there

  /** Where a path leads. A link could lead out of the folder, so none is followed. */
  private fun find(path: String): Found {
    val parts = path.split('/').filter { it.isNotEmpty() }
    if (parts.any { it == "." || it == ".." }) throw FolderProblem("link")
    var at = Found("/", disk.root(), null)
    for (part in parts) {
      val place = "${at.path.trimEnd('/')}/$part"
      val item = seen[place]?.let(disk::now)?.takeIf { it.name == part }
        ?: disk.items(at.item).firstOrNull { it.name == part }
        ?: throw FolderProblem("gone")
      if (item.sealed) throw FolderProblem("link")
      seen[place] = item
      at = Found(place, item, at)
    }
    return at
  }

  private fun changeable(path: String) = find(path).also { if (it.above == null) throw FolderProblem("closed") }

  /** Whether `other` is this very item, or lies somewhere in it. */
  private fun holds(found: Found, folder: OpenFolder, other: Found): Boolean {
    val id = found.item.id
    // Files and shared storage have the path in it, which also tells two added folders that overlap.
    if (other.item.id.startsWith("$id/")) return true
    return generateSequence(other) { it.above }.any { it.item.id == id } && (folder === this || other.item.id.contains('/') || other.item.id == id)
  }

  private fun forget(path: String) = seen.keys.removeAll { it == path || it.startsWith("$path/") }

  private fun told(item: Item, folder: Found) = told(item, "${folder.path.trimEnd('/')}/${item.name}")

  private fun told(item: Item, path: String): Map<String, Any> {
    seen[path] = item
    return mapOf(
      "path" to path, "name" to item.name, "folder" to item.folder, "size" to item.size.toDouble(),
      "modifiedAt" to item.modifiedAt.toDouble(), "readOnly" to item.readOnly,
    )
  }

  companion object {
    private const val HALF = ".misty-"
    private const val OLD = ".misty-old-"
    private const val MOVING = ".misty-move-"
    private val leavings = setOf(".ds_store", ".localized", "desktop.ini", "thumbs.db")
    private val turn = Any()

    /** One change at a time, so a name that was free still is. */
    private fun <T> alone(work: () -> T): T = synchronized(turn, work)

    fun pour(from: InputStream, to: OutputStream, size: Long, job: Job) {
      val some = ByteArray(1 shl 16)
      var done = 0L
      while (true) {
        job.check()
        val count = from.read(some)
        if (count < 0) break
        to.write(some, 0, count)
        done += count
        job.reached(done.toDouble() / size.coerceAtLeast(1))
      }
      to.flush()
    }

    private fun parent(path: String) = path.substringBeforeLast('/').ifEmpty { "/" }

    /** "notes.txt" goes on as "notes 2.txt", and "notes 2.txt" as "notes 3.txt", as on a computer. */
    fun names(name: String): Sequence<String> {
      val dot = name.lastIndexOf('.').takeIf { it > 0 && it < name.length - 1 } ?: name.length
      var (stem, first) = name.substring(0, dot) to 2
      val ending = name.substring(dot)
      val space = stem.lastIndexOf(' ')
      val number = stem.substring(space + 1)
      if (space > 0 && number.all(Char::isDigit) && !number.startsWith("0")) {
        number.toIntOrNull()?.takeIf { it in 2 until 1_000_000 }?.let {
          first = it + 1
          stem = stem.substring(0, space)
        }
      }
      return sequenceOf(name) + generateSequence(first) { it + 1 }.map { "$stem $it$ending" }
    }
  }
}
