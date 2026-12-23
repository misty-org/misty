import ExpoModulesCore
import Photos
import PhotosUI
import QuickLookThumbnailing
import UIKit
import UniformTypeIdentifiers

/// Gives Files the folders on this phone, and what iOS shows itself: its folder picker and its photo picker.
/// It decides nothing a person reads. Problems leave here as a code.
public class FoldersModule: Module {
  private let kept = KeptFolders(settings: .standard, documents: FileManager.default.urls(for: .documentDirectory, in: .userDomainMask)[0])
  private var jobs: [String: Job] = [:]
  private let turn = NSLock()
  private var picking: FolderPicking?

  public func definition() -> ModuleDefinition {
    Name("MistyFolders")
    Events("progress")

    AsyncFunction("folders") { () -> [[String: String]] in
      // Made now, so iOS's Files app has something to show before anything is added.
      _ = try? self.kept.ownFolder()
      return self.kept.all()
    }
    AsyncFunction("forget") { (id: String) in self.kept.forget(id) }
    AsyncFunction("pick") { (promise: Promise) in
      guard let page = self.appContext?.utilities?.currentViewController() else { return promise.reject(coded(FolderProblem.failed)) }
      self.picking = FolderPicking { [kept = self.kept] folder in
        guard let folder else { return promise.resolve() }
        DispatchQueue.global(qos: .userInitiated).async {
          let opened = folder.startAccessingSecurityScopedResource()
          defer { if opened { folder.stopAccessingSecurityScopedResource() } }
          do {
            try kept.keep(folder)
            promise.resolve()
          } catch { promise.reject(coded(error)) }
        }
      }
      self.picking?.show(over: page)
    }.runOnQueue(.main)

    AsyncFunction("list") { (id: String, path: String, hidden: Bool) in try await self.open(id) { try await $0.list(path, hidden: hidden) } }
    AsyncFunction("createFolder") { (id: String, into: String, name: String) in
      try await self.open(id) { try await $0.createFolder(in: into, name: name) }
    }
    AsyncFunction("rename") { (id: String, path: String, name: String) in try await self.open(id) { try await $0.rename(path, to: name) } }
    AsyncFunction("remove") { (id: String, path: String) in try await self.open(id) { try await $0.remove(path) } }
    // Ends a move to another place. `toId` is the folder on this phone where the copy is, if it is in one.
    AsyncFunction("removeCopied") { (id: String, path: String, items: [CopiedItem], toId: String?, landed: String) async throws -> Int in
      var copied: [String: Copied] = [:]
      for item in items { copied[item.path] = Copied(folder: item.folder, size: item.size, modifiedAt: item.modifiedAt) }
      let known = copied
      return try await self.open(id) { (folder: OpenFolder) async throws -> Int in
        guard let toId else { return try await folder.remove(path, copied: known, landed: nil) }
        return try await self.kept.open(toId) { try await folder.remove(path, copied: known, landed: try $0.find(landed)) }
      }
    }
    AsyncFunction("lies") { (id: String, path: String, toId: String, into: String) in
      try await self.open(id) { folder in try await self.kept.open(toId) { other in try folder.lies(path, other, into) } }
    }
    AsyncFunction("move") { (id: String, path: String, into: String) in try await self.open(id) { try await $0.move(path, into: into) } }
    AsyncFunction("copy") { (id: String, path: String, into: String) in try await self.open(id) { try await $0.copy(path, into: into) } }
    AsyncFunction("add") { (id: String, file: URL, name: String, into: String, job: String) in
      try await self.follow(job) { job in try await self.open(id) { try await $0.add(file, name: name, into: into, job) } }
    }
    // These three take the place of an item that is there, if it still has that size and age.
    AsyncFunction("moveOver") { (id: String, path: String, old: String, size: Int, modifiedAt: Double) in
      try await self.open(id) { try await $0.move(path, over: Old(path: old, size: size, modifiedAt: modifiedAt)) }
    }
    AsyncFunction("copyOver") { (id: String, path: String, old: String, size: Int, modifiedAt: Double) in
      try await self.open(id) { try await $0.copy(path, over: Old(path: old, size: size, modifiedAt: modifiedAt)) }
    }
    AsyncFunction("addOver") { (id: String, file: URL, old: String, size: Int, modifiedAt: Double, job: String) in
      try await self.follow(job) { job in
        try await self.open(id) { try await $0.add(file, over: Old(path: old, size: size, modifiedAt: modifiedAt), job) }
      }
    }
    AsyncFunction("save") { (id: String, path: String, file: URL, size: Int, modifiedAt: Double) in
      try await self.open(id) { try await $0.save(path, from: file, size: size, modifiedAt: modifiedAt) }
    }
    AsyncFunction("bring") { (id: String, path: String, job: String) async throws -> [String: Any] in
      let brought = try await self.follow(job) { job in
        try await self.open(id) { try await IncomingFile.bring(try $0.find(path), job) }
      }
      return ["uri": brought.place.absoluteString, "size": brought.size, "modifiedAt": brought.modifiedAt]
    }
    AsyncFunction("thumbnail") { (id: String, path: String, size: Double) in
      try await self.open(id) { folder in
        let request = QLThumbnailGenerator.Request(
          fileAt: try folder.find(path), size: CGSize(width: size, height: size), scale: 1, representationTypes: .thumbnail)
        let picture = try Brought.place(for: "small.png")
        try await QLThumbnailGenerator.shared.saveBestRepresentation(for: request, to: picture, as: .png)
        return picture.absoluteString
      }
    }

    AsyncFunction("bringPhoto") { (id: String, name: String, job: String) in
      try await self.follow(job) { job in
        let (place, part) = try await bringPhoto(id, name: name, job)
        return ["uri": place.absoluteString, "part": part] as [String: Any]
      }
    }
    AsyncFunction("choosePhotos") { (promise: Promise) in
      guard let page = self.appContext?.utilities?.currentViewController() else { return promise.reject(coded(FolderProblem.failed)) }
      PHPhotoLibrary.shared().presentLimitedLibraryPicker(from: page) { _ in promise.resolve() }
    }.runOnQueue(.main)

    Function("stop") { (job: String) in self.turn.withLock { self.jobs[job] }?.stop() }
  }

  private func open<Answer>(_ id: String, _ work: (OpenFolder) async throws -> Answer) async throws -> Answer {
    do { return try await kept.open(id, work) } catch { throw coded(error) }
  }

  private func follow<Answer>(_ id: String, _ work: (Job) async throws -> Answer) async throws -> Answer {
    let job = Job { [weak self] part in self?.sendEvent("progress", ["job": id, "part": part]) }
    turn.withLock { jobs[id] = job }
    defer { _ = turn.withLock { jobs.removeValue(forKey: id) } }
    do { return try await work(job) } catch { throw coded(job.stopped ? FolderProblem.stopped : error) }
  }
}

/// Something that a move has copied, as it was then.
struct CopiedItem: Record {
  @Field var path: String = ""
  @Field var folder: Bool = false
  @Field var size: Int = 0
  @Field var modifiedAt: Double = 0
}

private func coded(_ error: Error) -> Exception {
  error as? Exception ?? Exception(name: "Folders", description: error.localizedDescription, code: FolderProblem(error).rawValue)
}

/// Where contents brought to this phone wait to be shown. It is emptied the first time it is used after a start.
enum Brought {
  private static let folder: URL = {
    let folder = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0].appendingPathComponent("files", isDirectory: true)
    try? FileManager.default.removeItem(at: folder)
    return folder
  }()

  static func place(for name: String) throws -> URL {
    let own = folder.appendingPathComponent(UUID().uuidString, isDirectory: true)
    try FileManager.default.createDirectory(at: own, withIntermediateDirectories: true)
    return own.appendingPathComponent(name)
  }
}

/// iOS's own folder picker. It answers once, with nothing if it was closed.
private final class FolderPicking: NSObject, UIDocumentPickerDelegate, UIAdaptivePresentationControllerDelegate {
  private var answer: ((URL?) -> Void)?

  init(_ answer: @escaping (URL?) -> Void) { self.answer = answer }

  func show(over page: UIViewController) {
    let picker = UIDocumentPickerViewController(forOpeningContentTypes: [.folder])
    picker.delegate = self
    picker.presentationController?.delegate = self
    page.present(picker, animated: true)
  }

  private func finish(_ folder: URL?) {
    answer?(folder)
    answer = nil
  }

  func documentPicker(_ controller: UIDocumentPickerViewController, didPickDocumentsAt urls: [URL]) { finish(urls.first) }
  func documentPickerWasCancelled(_ controller: UIDocumentPickerViewController) { finish(nil) }
  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) { finish(nil) }
}
