import Foundation

/// Why something didn't happen. JavaScript turns the code into a sentence.
enum FolderProblem: String, Error {
  /// The whole folder can't be opened any more.
  case folder
  case gone, closed, full, offline, changed, stopped, failed
  /// Misty's own folder was picked, or a folder around it.
  case own
  /// A link, which may lead out of the folder.
  case link
  case readOnly = "read_only"

  init(_ error: Error) {
    if let known = error as? FolderProblem {
      self = known
      return
    }
    let error = error as NSError
    switch (error.domain, error.code) {
    case (NSCocoaErrorDomain, NSFileNoSuchFileError), (NSCocoaErrorDomain, NSFileReadNoSuchFileError), (NSPOSIXErrorDomain, Int(ENOENT)):
      self = .gone
    case (NSCocoaErrorDomain, NSFileReadNoPermissionError), (NSCocoaErrorDomain, NSFileWriteNoPermissionError),
      (NSPOSIXErrorDomain, Int(EACCES)), (NSPOSIXErrorDomain, Int(EPERM)):
      self = .closed
    case (NSCocoaErrorDomain, NSFileWriteOutOfSpaceError), (NSPOSIXErrorDomain, Int(ENOSPC)), (NSPOSIXErrorDomain, Int(EDQUOT)):
      self = .full
    case (NSCocoaErrorDomain, NSFileWriteVolumeReadOnlyError), (NSPOSIXErrorDomain, Int(EROFS)):
      self = .readOnly
    case (NSCocoaErrorDomain, NSUserCancelledError), (NSPOSIXErrorDomain, Int(ECANCELED)):
      self = .stopped
    case (NSCocoaErrorDomain, NSUbiquitousFileUnavailableError), (NSCocoaErrorDomain, NSUbiquitousFileUbiquityServerNotAvailable),
      (NSURLErrorDomain, _), ("NSFileProviderErrorDomain", -1004), ("PHPhotosErrorDomain", 3164), ("PHPhotosErrorDomain", 3169):
      self = .offline
    default:
      self = (error.userInfo[NSUnderlyingErrorKey] as? Error).map(FolderProblem.init) ?? .failed
    }
  }
}

/// Work a person can follow and stop.
final class Job: @unchecked Sendable {
  private(set) var stopped = false
  var onStop: (() -> Void)?
  private let told: (Double) -> Void
  private var last = 0.0

  init(told: @escaping (Double) -> Void = { _ in }) { self.told = told }

  func stop() {
    stopped = true
    onStop?()
  }

  /// How much is done, from 0 to 1. Steps too small to see aren't passed on.
  func reached(_ part: Double) {
    guard part - last >= 0.01 else { return }
    last = part
    told(part)
  }
}

/// What a new item takes the place of, as it was when the person said so.
struct Old {
  let path: String, size: Int, modifiedAt: Double
}

/// A folder while Misty may use it. Paths in it start with a slash, which is the folder itself.
struct OpenFolder {
  let root: URL

  func list(_ path: String) async throws -> [[String: Any]] {
    try await coordinated([.readingIntent(with: try find(path), options: .withoutChanges)]) { urls, _ in
      let inside = path == "/" ? "" : path
      return try FileManager.default.contentsOfDirectory(at: urls[0], includingPropertiesForKeys: Array(OpenFolder.facts)).compactMap { url in
        OpenFolder.describe(url, path: "\(inside)/\(OpenFolder.shownName(url))")
      }
    }
  }

  func createFolder(in path: String, name: String) async throws -> [String: Any] {
    let into = try find(path)
    let part = OpenFolder.hidden(in: into)
    defer { try? FileManager.default.removeItem(at: part) }
    try await coordinated([.writingIntent(with: part, options: .forReplacing)]) { urls, _ in
      try FileManager.default.createDirectory(at: urls[0], withIntermediateDirectories: false)
    }
    return try described(try await settle(part, in: into, as: name))
  }

  func rename(_ path: String, to name: String) async throws -> [String: Any] {
    let item = try find(path)
    return try described(try await settle(item, in: item.deletingLastPathComponent(), as: name))
  }

  func remove(_ path: String) async throws {
    let item = try find(path)
    guard item != root else { throw FolderProblem.closed }
    try await coordinated([.writingIntent(with: item, options: .forDeleting)]) { urls, _ in
      try FileManager.default.removeItem(at: OpenFolder.stored(urls[0]) ?? urls[0])
    }
  }

  func move(_ path: String, into: String) async throws {
    let item = try find(path)
    _ = try await settle(item, in: try find(into), as: item.lastPathComponent)
  }

  /// Moves an item to the place and name of another one, which is gone afterwards.
  func move(_ path: String, over old: Old) async throws -> [String: Any] {
    try described(try await swap(try find(path), for: old))
  }

  func copy(_ path: String, into: String) async throws {
    let item = try find(path)
    let folder = try find(into)
    _ = try await bring(item, into: folder, Job()) { try await settle($0, in: folder, as: item.lastPathComponent) }
  }

  func copy(_ path: String, over old: Old) async throws {
    let (item, place) = (try find(path), try find(old.path))
    try OpenFolder.apart(item, place)
    _ = try await bring(item, into: place.deletingLastPathComponent(), Job()) { try await swap($0, for: old) }
  }

  func add(_ file: URL, name: String, into: String, _ job: Job) async throws -> [String: Any] {
    let folder = try find(into)
    return try described(try await bring(file, into: folder, job) { try await settle($0, in: folder, as: name) })
  }

  func add(_ file: URL, over old: Old, _ job: Job) async throws -> [String: Any] {
    let folder = try find(old.path).deletingLastPathComponent()
    return try described(try await bring(file, into: folder, job) { try await swap($0, for: old) })
  }

  /// Puts new contents in a file, only if it is still the size and age it was when it was opened.
  func save(_ path: String, from file: URL, size: Int, modifiedAt: Double) async throws -> [String: Any] {
    let item = try find(path)
    let part = OpenFolder.hidden(in: item.deletingLastPathComponent())
    defer { try? FileManager.default.removeItem(at: part) }
    try await coordinated([.writingIntent(with: item, options: .forReplacing), .writingIntent(with: part, options: .forReplacing)]) { urls, _ in
      func check() throws {
        guard let now = OpenFolder.describe(urls[0], path: path) else { throw FolderProblem.gone }
        guard now["size"] as? Int == size, now["modifiedAt"] as? Double == modifiedAt else { throw FolderProblem.changed }
      }
      try check()
      try duplicate(file, to: urls[1], Job())
      // A copy keeps the date of what it was copied from, which would hide this change from the next check.
      try FileManager.default.setAttributes([.modificationDate: Date()], ofItemAtPath: urls[1].path)
      try check()
      _ = try FileManager.default.replaceItemAt(urls[0], withItemAt: urls[1])
    }
    return try described(item)
  }

  /// Where a path leads. A link could lead out of the folder, so none is followed.
  func find(_ path: String) throws -> URL {
    var url = root
    for part in path.split(separator: "/") {
      guard part != ".", part != ".." else { throw FolderProblem.link }
      url.appendPathComponent(String(part))
      if try OpenFolder.isLink(url) { throw FolderProblem.link }
    }
    return url
  }

  // MARK: - Never replacing unasked, never leaving a half

  /// Copies under a hidden name and lets `land` put it in place once it is whole, so a stop or a failure leaves nothing behind.
  private func bring(_ item: URL, into: URL, _ job: Job, _ land: (URL) async throws -> URL) async throws -> URL {
    let part = OpenFolder.hidden(in: into)
    defer { try? FileManager.default.removeItem(at: part) }
    OpenFolder.sweep(into)
    try await coordinated([.readingIntent(with: item), .writingIntent(with: part, options: .forReplacing)]) { urls, _ in
      try duplicate(urls[0], to: urls[1], job)
    }
    if job.stopped { throw FolderProblem.stopped }
    return try await land(part)
  }

  /// Puts an item that is whole in the place of another one. Until that has worked, the old one stays as it was. It
  /// refuses once the old one isn't what the person was asked about, because nothing can bring it back.
  private func swap(_ item: URL, for old: Old) async throws -> URL {
    let place = try find(old.path)
    guard place != root else { throw FolderProblem.closed }
    try OpenFolder.apart(item, place)
    if OpenFolder.stored(place) == nil {
      return try await settle(item, in: place.deletingLastPathComponent(), as: place.lastPathComponent)
    }
    try await coordinated([.writingIntent(with: item, options: .forMoving), .writingIntent(with: place, options: .forReplacing)]) { urls, coordinator in
      let kind = try FileManager.default.attributesOfItem(atPath: urls[0].path)[.type] as? FileAttributeType
      guard let now = OpenFolder.describe(urls[1], path: old.path), now["folder"] as? Bool == (kind == .typeDirectory),
        now["size"] as? Int == old.size, now["modifiedAt"] as? Double == old.modifiedAt
      else { throw FolderProblem.changed }
      if let waiting = OpenFolder.stored(urls[1]), waiting.lastPathComponent != urls[1].lastPathComponent {
        // Only a stand-in for what is in iCloud is here, under a name of its own.
        guard try OpenFolder.moveIntoGap(urls[0], to: urls[1]) else { throw FolderProblem.changed }
        try? FileManager.default.removeItem(at: waiting)
      } else {
        _ = try FileManager.default.replaceItemAt(urls[1], withItemAt: urls[0], options: .usingNewMetadataOnly)
      }
      coordinator.item(at: urls[0], didMoveTo: urls[1])
    }
    return place
  }

  /// Neither may hold the other, or what is copied would go away with what it replaces.
  private static func apart(_ item: URL, _ place: URL) throws {
    let (one, other) = (item.path + "/", place.path + "/")
    guard !one.hasPrefix(other), !other.hasPrefix(one) else { throw FolderProblem.failed }
  }

  /// Moves an item to the name asked for or, where that is taken, the next one with a number.
  private func settle(_ item: URL, in folder: URL, as name: String) async throws -> URL {
    guard !name.isEmpty, !name.hasPrefix("."), !name.contains("/") else { throw FolderProblem.failed }
    for name in [name] + OpenFolder.numbered(name) {
      let place = folder.appendingPathComponent(name)
      if place.path == item.path { return item }
      if OpenFolder.stored(place) != nil { continue }
      let moved = try await coordinated([.writingIntent(with: item, options: .forMoving), .writingIntent(with: place, options: .forReplacing)]) { urls, coordinator in
        guard try OpenFolder.moveIntoGap(urls[0], to: urls[1]) else { return false }
        coordinator.item(at: urls[0], didMoveTo: urls[1])
        return true
      }
      if moved { return place }
    }
    throw FolderProblem.failed
  }

  /// False if something took the name first.
  private static func moveIntoGap(_ item: URL, to place: URL) throws -> Bool {
    if renamex_np(item.path, place.path, UInt32(RENAME_EXCL)) == 0 { return true }
    switch errno {
    case EEXIST: return false
    // Some drives can't promise this, so there the name is looked at first.
    case ENOTSUP, EINVAL, EXDEV:
      if stored(place) != nil { return false }
      try FileManager.default.moveItem(at: item, to: place)
      return true
    case let code: throw NSError(domain: NSPOSIXErrorDomain, code: Int(code))
    }
  }

  /// "notes.txt" goes on as "notes 2.txt", and "notes 2.txt" as "notes 3.txt", as on a computer.
  static func numbered(_ name: String) -> [String] {
    let dot = name.lastIndex(of: ".").flatMap { $0 > name.startIndex && $0 < name.index(before: name.endIndex) ? $0 : nil }
    var stem = String(name[..<(dot ?? name.endIndex)])
    let ending = dot.map { String(name[$0...]) } ?? ""
    var first = 2
    if let space = stem.lastIndex(of: " "), space > stem.startIndex {
      let number = stem[stem.index(after: space)...]
      if !number.hasPrefix("0"), !number.hasPrefix("+"), let last = Int(number), last >= 2, last < 1_000_000 {
        first = last + 1
        stem = String(stem[..<space])
      }
    }
    return (first..<first + 10_000).map { "\(stem) \($0)\(ending)" }
  }

  private static func hidden(in folder: URL) -> URL {
    // iCloud leaves names with this ending on the phone.
    folder.appendingPathComponent(".misty-\(UUID().uuidString).tmp")
  }

  /// Removes copies that were cut off because Misty was closed in the middle.
  private static func sweep(_ folder: URL) {
    for left in (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
    where left.lastPathComponent.hasPrefix(".misty-") && left.pathExtension == "tmp" {
      // A date from the copied item says nothing, so this asks when the copy itself was made.
      guard let made = try? left.resourceValues(forKeys: [.attributeModificationDateKey]).attributeModificationDate else { continue }
      if made < Date(timeIntervalSinceNow: -86_400) { try? FileManager.default.removeItem(at: left) }
    }
  }

  // MARK: - What is there

  private static let facts: Set<URLResourceKey> = [
    .isDirectoryKey, .isSymbolicLinkKey, .isHiddenKey, .isWritableKey, .fileSizeKey, .contentModificationDateKey,
  ]

  private func described(_ url: URL) throws -> [String: Any] {
    let path = String(url.path.dropFirst(root.path.count))
    guard let item = OpenFolder.describe(URL(fileURLWithPath: url.path), path: path) else { throw FolderProblem.gone }
    return item
  }

  /// Nothing for what a person doesn't see: hidden items, and links.
  private static func describe(_ url: URL, path: String) -> [String: Any]? {
    guard let place = stored(url), let facts = try? place.resourceValues(forKeys: facts), facts.isSymbolicLink != true else { return nil }
    let name = shownName(url)
    let waiting = place.lastPathComponent != name
    guard !name.hasPrefix("."), waiting || facts.isHidden != true else { return nil }
    let kept = waiting ? NSDictionary(contentsOf: place) : nil
    return [
      "path": path,
      "name": name,
      "folder": kept.map { $0["NSURLFileResourceTypeKey"] as? String == URLFileResourceType.directory.rawValue } ?? (facts.isDirectory == true),
      "size": kept.map { $0["NSURLFileSizeKey"] as? Int ?? 0 } ?? facts.fileSize ?? 0,
      "modifiedAt": ((facts.contentModificationDate?.timeIntervalSince1970 ?? 0) * 1000).rounded(),
      "readOnly": facts.isWritable == false,
    ]
  }

  /// Before iOS 18, "notes.txt" that is still in iCloud is on the phone as ".notes.txt.icloud".
  private static func shownName(_ url: URL) -> String {
    let name = url.lastPathComponent
    return name.hasPrefix(".") && name.hasSuffix(".icloud") && name.count > 8 ? String(name.dropFirst().dropLast(7)) : name
  }

  /// The item itself or what stands in for it while it is in iCloud, or nothing.
  private static func stored(_ url: URL) -> URL? {
    let waiting = url.deletingLastPathComponent().appendingPathComponent(".\(url.lastPathComponent).icloud")
    return [url, waiting].first { (try? FileManager.default.attributesOfItem(atPath: $0.path)) != nil }
  }

  private static func isLink(_ url: URL) throws -> Bool {
    (try? FileManager.default.attributesOfItem(atPath: url.path))?[.type] as? FileAttributeType == .typeSymbolicLink
  }
}

private let line: OperationQueue = {
  let queue = OperationQueue()
  queue.qualityOfService = .userInitiated
  return queue
}()

/// Works on items while no other app changes them, off the main thread. iOS first brings what is still in iCloud.
func coordinated<Answer>(_ intents: [NSFileAccessIntent], _ work: @escaping ([URL], NSFileCoordinator) throws -> Answer) async throws -> Answer {
  try await withCheckedThrowingContinuation { answer in
    nonisolated(unsafe) let coordinator = NSFileCoordinator()
    coordinator.coordinate(with: intents, queue: line) { problem in
      answer.resume(with: Result {
        if let problem { throw problem }
        return try work(intents.map(\.url), coordinator)
      })
    }
  }
}

/// Copies a file or folder. It takes no room or time where the system can share the contents, and tells how far it is where it can't.
func duplicate(_ item: URL, to place: URL, _ job: Job) throws {
  final class Copying {
    let job: Job, size: Double
    var problem: Int32 = 0
    init(_ job: Job, _ size: Double) { (self.job, self.size) = (job, size) }
  }
  let size = (try? FileManager.default.attributesOfItem(atPath: item.path))?[.size] as? Double
  let copying = Copying(job, max(size ?? 1, 1))
  let step: copyfile_callback_t = { what, stage, state, _, _, copying in
    let copying = Unmanaged<Copying>.fromOpaque(copying!).takeUnretainedValue()
    // Going on after a problem tries the same step again, for ever. Only a mark the drive can't hold is left out.
    if stage == COPYFILE_ERR, what != COPYFILE_COPY_XATTR {
      copying.problem = errno
      return COPYFILE_QUIT
    }
    var done: off_t = 0
    if what == COPYFILE_COPY_DATA, copyfile_state_get(state, UInt32(COPYFILE_STATE_COPIED), &done) == 0 {
      copying.job.reached(Double(done) / copying.size)
    }
    return copying.job.stopped ? COPYFILE_QUIT : COPYFILE_CONTINUE
  }
  let state = copyfile_state_alloc()
  defer { copyfile_state_free(state) }
  copyfile_state_set(state, UInt32(COPYFILE_STATE_STATUS_CB), unsafeBitCast(step, to: UnsafeRawPointer.self))
  let result = withExtendedLifetime(copying) {
    copyfile_state_set(state, UInt32(COPYFILE_STATE_STATUS_CTX), Unmanaged.passUnretained(copying).toOpaque())
    return copyfile(item.path, place.path, state, copyfile_flags_t(COPYFILE_CLONE | COPYFILE_RECURSIVE))
  }
  let code = copying.problem == 0 ? errno : copying.problem
  if job.stopped { throw FolderProblem.stopped }
  if result != 0 { throw NSError(domain: NSPOSIXErrorDomain, code: Int(code)) }
}
