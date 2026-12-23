import Foundation

/// Folders from other apps that a person added. iOS only opens one again through the bookmark made while it was open.
struct KeptFolders {
  static let misty = "misty"
  private static let start = "misty.folder."

  let settings: UserDefaults
  /// The app's Documents folder, which holds Misty's own folder.
  let documents: URL

  /// In the order they were added.
  func all() -> [[String: String]] {
    settings.dictionaryRepresentation().keys.filter { $0.hasPrefix(KeptFolders.start) }.sorted().compactMap { key in
      (settings.dictionary(forKey: key)?["name"] as? String).map { ["id": String(key.dropFirst(KeptFolders.start.count)), "name": $0] }
    }
  }

  /// Keeps a folder that is open now. One that is already kept is kept anew, which also mends one that stopped opening.
  func keep(_ folder: URL) throws {
    guard !within(documents, folder), !within(folder, documents) else { throw FolderProblem.own }
    let known = all().compactMap { $0["id"] }.first { settings.dictionary(forKey: KeptFolders.start + $0)?["path"] as? String == folder.path }
    try write(folder, as: known ?? String(Int(Date().timeIntervalSince1970 * 1000)))
  }

  func forget(_ id: String) {
    settings.removeObject(forKey: KeptFolders.start + id)
  }

  /// Opens a folder only for as long as the work takes.
  func open<Answer>(_ id: String, _ work: (OpenFolder) async throws -> Answer) async throws -> Answer {
    if id == KeptFolders.misty { return try await work(OpenFolder(root: try ownFolder())) }
    guard let bookmark = settings.dictionary(forKey: KeptFolders.start + id)?["bookmark"] as? Data else { throw FolderProblem.folder }
    var stale = false
    guard let folder = try? URL(resolvingBookmarkData: bookmark, bookmarkDataIsStale: &stale) else { throw FolderProblem.folder }
    let opened = folder.startAccessingSecurityScopedResource()
    defer { if opened { folder.stopAccessingSecurityScopedResource() } }
    // A bookmark follows a folder that was deleted into the bin.
    guard !folder.pathComponents.contains(".Trash"), FileManager.default.isReadableFile(atPath: folder.path) else { throw FolderProblem.folder }
    if stale { try? write(folder, as: id) }
    return try await work(OpenFolder(root: folder))
  }

  /// Misty's own folder. A person can delete it in iOS's Files app, so it is made again when it is needed.
  func ownFolder() throws -> URL {
    let folder = documents.appendingPathComponent("Misty", isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
    return folder
  }

  private func write(_ folder: URL, as id: String) throws {
    let kept: [String: Any] = ["name": folder.lastPathComponent, "path": folder.path, "bookmark": try folder.bookmarkData()]
    settings.set(kept, forKey: KeptFolders.start + id)
  }

  private func within(_ folder: URL, _ other: URL) -> Bool {
    let (folder, other) = (folder.resolvingSymlinksInPath().pathComponents, other.resolvingSymlinksInPath().pathComponents)
    return other.starts(with: folder)
  }
}
