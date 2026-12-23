import Photos
import UIKit

/// Copies a file out of its folder, once iOS has brought it from iCloud or another service.
/// It is a document because that is the only thing that says how far iOS has got.
final class IncomingFile: UIDocument {
  private var place: URL?
  private var job = Job()
  private var problem: Error?
  private var age: (size: Int, modifiedAt: Double)?

  /// Answers with where the copy is, and with what the file was when it was made.
  @MainActor static func bring(_ file: URL, _ job: Job) async throws -> (place: URL, size: Int, modifiedAt: Double) {
    let place = try Brought.place(for: file.lastPathComponent)
    let document = IncomingFile(fileURL: file)
    (document.place, document.job) = (place, job)
    let watch = Task { @MainActor in
      while !Task.isCancelled {
        if document.documentState.contains(.progressAvailable), let progress = document.progress {
          if job.stopped { progress.cancel() }
          job.reached(progress.fractionCompleted)
        }
        try await Task.sleep(nanoseconds: 200_000_000)
      }
    }
    let opened = await document.open()
    watch.cancel()
    if opened { await document.close() }
    if job.stopped { throw FolderProblem.stopped }
    guard opened, let age = document.age else { throw document.problem ?? FolderProblem.failed }
    return (place, age.size, age.modifiedAt)
  }

  /// iOS calls this off the main thread, while no other app changes the file.
  override func read(from url: URL) throws {
    guard let place else { throw FolderProblem.failed }
    do {
      // Asked before the copy, so a change during it shows as one.
      age = try OpenFolder.age(of: url)
      try duplicate(url, to: place, job)
    } catch {
      problem = error
      throw error
    }
  }

  override func handleError(_ error: Error, userInteractionPermitted: Bool) {
    problem = problem ?? error
    finishedHandlingError(error, recovered: false)
  }
}

/// Writes a picture or video as it is in Photos, with its edits, fetching it from iCloud if it is only there. `part` says
/// that Photos has more of it: a Live Photo's video, what it was before its edits, or a RAW file.
func bringPhoto(_ id: String, name: String, _ job: Job) async throws -> (place: URL, part: Bool) {
  guard let photo = PHAsset.fetchAssets(withLocalIdentifiers: [id], options: nil).firstObject else { throw FolderProblem.gone }
  let parts = PHAssetResource.assetResources(for: photo)
  let wanted: [PHAssetResourceType] = [.fullSizePhoto, .fullSizeVideo, .photo, .video]
  guard let part = wanted.lazy.compactMap({ kind in parts.first { $0.type == kind } }).first else { throw FolderProblem.gone }

  let more: [PHAssetResourceType] = wanted + [.pairedVideo, .fullSizePairedVideo, .alternatePhoto, .audio]
  let isPart = parts.contains { $0 !== part && more.contains($0.type) }

  // An edited picture can be of another kind than the one it was made from.
  let ending = (part.originalFilename as NSString).pathExtension
  let place = try Brought.place(for: (name as NSString).deletingPathExtension + (ending.isEmpty ? "" : ".\(ending)"))
  FileManager.default.createFile(atPath: place.path, contents: nil)
  let file = try FileHandle(forWritingTo: place)
  defer { try? file.close() }

  let options = PHAssetResourceRequestOptions()
  options.isNetworkAccessAllowed = true
  options.progressHandler = { job.reached($0) }
  let photos = PHAssetResourceManager.default()
  var problem: Error?
  do {
    try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
      let request = photos.requestData(for: part, options: options) { data in
        guard problem == nil else { return }
        do { try file.write(contentsOf: data) } catch { problem = error }
      } completionHandler: { error in
        if let error = problem ?? error { done.resume(throwing: error) } else { done.resume() }
      }
      job.onStop = { photos.cancelDataRequest(request) }
    }
    if job.stopped { throw FolderProblem.stopped }
  } catch {
    try? FileManager.default.removeItem(at: place)
    throw error
  }
  return (place, isPart)
}
