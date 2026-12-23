// Tries ios/OpenFolder.swift and ios/KeptFolders.swift on this Mac, in a throwaway folder: `npm run test:folders`.
import Foundation

let files = FileManager.default
let ground = files.temporaryDirectory.resolvingSymlinksInPath().appendingPathComponent("misty-folders-\(UUID().uuidString)")
let root = ground.appendingPathComponent("root")
let folder = OpenFolder(root: root)
var broken = 0

func check(_ what: String, _ holds: Bool) {
  print(holds ? "ok      \(what)" : "BROKEN  \(what)")
  if !holds { broken += 1 }
}
func problem(_ work: () async throws -> Any) async -> FolderProblem? {
  do { _ = try await work() } catch { return FolderProblem(error) }
  return nil
}
func write(_ path: String, _ text: String) throws {
  let file = root.appendingPathComponent(path)
  try files.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
  try Data(text.utf8).write(to: file)
}
func text(_ path: String) -> String? { try? String(contentsOf: root.appendingPathComponent(path), encoding: .utf8) }
func names(_ path: String = "/") async throws -> [String] { try await folder.list(path).compactMap { $0["name"] as? String }.sorted() }
func left() -> [String] { (files.enumerator(atPath: root.path)?.allObjects as? [String] ?? []).filter { $0.contains(".misty-") } }

func trial() async throws {
  try files.createDirectory(at: root, withIntermediateDirectories: true)

  check("numbers go on as on a computer", ["photo.jpg", "notes 2.txt", "archive", "Report 10.pdf", "Take 1.mov", "a.", ".env"].map { OpenFolder.numbered($0)[0] }
    == ["photo 2.jpg", "notes 3.txt", "archive 2", "Report 11.pdf", "Take 1 2.mov", "a. 2", ".env 2"])

  try write("notes.txt", "one")
  try write(".secret", "x")
  try write("Trip #1 100%/día.txt", "hola")
  try files.createSymbolicLink(at: root.appendingPathComponent("way out"), withDestinationURL: ground)
  try Data("outside".utf8).write(to: ground.appendingPathComponent("outside.txt"))
  let all = try await folder.list("/")
  check("lists without hidden items and links", all.compactMap { $0["name"] as? String }.sorted() == ["Trip #1 100%", "notes.txt"])
  let notes = all.first { $0["name"] as? String == "notes.txt" }!
  check("says path, size and kind", notes["path"] as? String == "/notes.txt" && notes["size"] as? Int == 3 && notes["folder"] as? Bool == false)
  let day = try await folder.list("/Trip #1 100%")
  check("lists inside a folder", day.first?["path"] as? String == "/Trip #1 100%/día.txt")
  check("doesn't follow a link out", await problem { try await folder.list("/way out") } == .link)
  check("doesn't climb out", await problem { try await folder.list("/../") } == .link)
  check("doesn't change through a link", await problem { try await folder.remove("/way out/outside.txt") } == .link)
  check("a missing folder is gone", await problem { try await folder.list("/nowhere") } == .gone)

  let kept = try PropertyListSerialization.data(fromPropertyList: ["NSURLFileSizeKey": 4096, "NSURLNameKey": "cloud.pdf", "NSURLFileResourceTypeKey": "NSURLFileResourceTypeRegular"], format: .binary, options: 0)
  try kept.write(to: root.appendingPathComponent(".cloud.pdf.icloud"))
  let cloud = try await folder.list("/").first { $0["name"] as? String == "cloud.pdf" }
  check("lists what is still in iCloud", cloud?["size"] as? Int == 4096 && cloud?["path"] as? String == "/cloud.pdf")
  let beside = try await folder.add(root.appendingPathComponent("notes.txt"), name: "cloud.pdf", into: "/", Job())
  check("doesn't take the name of what is still in iCloud", beside["name"] as? String == "cloud 2.pdf")
  try await folder.remove("/cloud.pdf")
  check("removes what is still in iCloud", try await !names().contains("cloud.pdf"))

  let made = try await folder.createFolder(in: "/", name: "New")
  check("makes a folder", made["folder"] as? Bool == true && made["path"] as? String == "/New")
  check("a taken folder name gets a number", try await folder.createFolder(in: "/", name: "New")["name"] as? String == "New 2")
  try write("other.txt", "two")
  check("a rename never replaces", try await folder.rename("/other.txt", to: "notes.txt")["name"] as? String == "notes 2.txt" && text("notes.txt") == "one" && text("notes 2.txt") == "two")
  check("a rename to its own name does nothing", try await folder.rename("/notes.txt", to: "notes.txt")["name"] as? String == "notes.txt")
  check("a name can't lead elsewhere", await problem { try await folder.rename("/notes.txt", to: "../escaped.txt") } == .failed)

  try await folder.copy("/notes.txt", into: "/")
  check("copying beside itself gets a number", text("notes 3.txt") == "one")
  try await folder.copy("/Trip #1 100%", into: "/New")
  check("copies a whole folder", text("New/Trip #1 100%/día.txt") == "hola")
  try await folder.move("/notes 3.txt", into: "/New")
  check("moves", text("New/notes 3.txt") == "one" && text("notes 3.txt") == nil)
  try write("notes 3.txt", "three")
  try await folder.move("/notes 3.txt", into: "/New")
  check("a move never replaces", text("New/notes 3.txt") == "one" && text("New/notes 4.txt") == "three")
  try await folder.remove("/New/Trip #1 100%")
  check("removes a folder", text("New/Trip #1 100%/día.txt") == nil)
  check("never removes the place itself", await problem { try await folder.remove("/") } == .closed && files.fileExists(atPath: root.path))

  let opened = try await folder.list("/").first { $0["name"] as? String == "notes.txt" }!
  let (size, age) = (opened["size"] as! Int, opened["modifiedAt"] as! Double)
  let changed = ground.appendingPathComponent("changed.txt")
  try files.copyItem(at: root.appendingPathComponent("notes.txt"), to: changed)
  try Data("one more".utf8).write(to: changed)
  let saved = try await folder.save("/notes.txt", from: changed, size: size, modifiedAt: age)
  check("saves over what was opened", text("notes.txt") == "one more" && saved["size"] as? Int == 8)
  check("doesn't save over something newer", await problem { try await folder.save("/notes.txt", from: changed, size: size, modifiedAt: age) } == .changed && text("notes.txt") == "one more")
  check("saves again from what it gave back", await problem { try await folder.save("/notes.txt", from: changed, size: saved["size"] as! Int, modifiedAt: saved["modifiedAt"] as! Double) } == nil)
  check("doesn't bring back a deleted file", await problem { try await folder.save("/lost.txt", from: changed, size: 1, modifiedAt: 1) } == .gone && text("lost.txt") == nil)

  func old(_ path: String) async throws -> Old {
    let item = try await folder.list((path as NSString).deletingLastPathComponent).first { $0["path"] as? String == path }!
    return Old(path: path, size: item["size"] as! Int, modifiedAt: item["modifiedAt"] as! Double)
  }
  try write("Swap/in/plan.txt", "new")
  try write("Swap/plan.txt", "the old one")
  let asked = try await old("/Swap/plan.txt")
  try await folder.copy("/Swap/in/plan.txt", over: asked)
  check("a copy takes the place it was asked to", try await names("/Swap") == ["in", "plan.txt"] && text("Swap/plan.txt") == "new" && text("Swap/in/plan.txt") == "new")
  try write("Swap/plan.txt", "changed since")
  for (what, work) in [
    ("copy", { try await folder.copy("/Swap/in/plan.txt", over: asked) }),
    ("move", { _ = try await folder.move("/Swap/in/plan.txt", over: asked) }),
    ("added file", { _ = try await folder.add(changed, over: asked, Job()) }),
  ] as [(String, () async throws -> Void)] {
    check("a \(what) doesn't replace what changed since", await problem { try await work() } == .changed && text("Swap/plan.txt") == "changed since" && text("Swap/in/plan.txt") == "new" && left().isEmpty)
  }
  let halted = Job()
  halted.stop()
  let again = try await old("/Swap/plan.txt")
  check("a stopped replace leaves the old one", await problem { try await folder.add(changed, over: again, halted) } == .stopped && text("Swap/plan.txt") == "changed since" && left().isEmpty)
  check("a failed replace leaves the old one", await problem { try await folder.add(ground.appendingPathComponent("no such file"), over: again, Job()) } == .gone && text("Swap/plan.txt") == "changed since" && left().isEmpty)
  let moved = try await folder.move("/Swap/in/plan.txt", over: again)
  check("a move takes the place too", moved["path"] as? String == "/Swap/plan.txt" && text("Swap/plan.txt") == "new" && text("Swap/in/plan.txt") == nil)
  try write("Swap/Trip/old.txt", "old")
  try write("Swap/in/Trip/new.txt", "new")
  _ = try await folder.move("/Swap/in/Trip", over: try await old("/Swap/Trip"))
  check("a folder takes a folder's place", try await names("/Swap/Trip") == ["new.txt"] && text("Swap/in/Trip/new.txt") == nil)
  let trip = try await old("/Swap/Trip")
  check("a file never takes a folder's place", await problem { try await folder.add(changed, over: trip, Job()) } == .changed && text("Swap/Trip/new.txt") == "new")
  try write("Swap/Trip/Trip/deep.txt", "deep")
  let outer = try await old("/Swap/Trip")
  check("nothing replaces the folder it is in", await problem { try await folder.copy("/Swap/Trip/Trip", over: outer) } == .failed && text("Swap/Trip/Trip/deep.txt") == "deep")
  check("a missing old one is no problem", try await folder.add(changed, over: Old(path: "/Swap/gone.txt", size: 1, modifiedAt: 1), Job())["name"] as? String == "gone.txt")
  try kept.write(to: root.appendingPathComponent("Swap/.far.pdf.icloud"))
  let far = try await old("/Swap/far.pdf")
  _ = try await folder.add(changed, over: far, Job())
  check("takes the place of what is still in iCloud", text("Swap/far.pdf") != nil && !files.fileExists(atPath: root.appendingPathComponent("Swap/.far.pdf.icloud").path))

  try await moveTrial()

  let stopped = Job()
  stopped.stop()
  let before = try await names()
  check("a stopped copy says so", await problem { try await folder.add(changed, name: "stopped.txt", into: "/", stopped) } == .stopped)
  check("and leaves nothing", try await names() == before && left().isEmpty)
  check("a failed copy leaves nothing", await problem { try await folder.add(ground.appendingPathComponent("no such file"), name: "x", into: "/", Job()) } == .gone && left().isEmpty)

  try files.setAttributes([.posixPermissions: 0o555], ofItemAtPath: root.appendingPathComponent("New").path)
  check("a closed folder says so", await problem { try await folder.createFolder(in: "/New", name: "a") } == .closed)
  try files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: root.appendingPathComponent("New").path)

  await withTaskGroup(of: Void.self) { group in
    for _ in 0..<20 { group.addTask { _ = try? await folder.add(changed, name: "same.txt", into: "/New", Job()) } }
  }
  check("twenty copies at once all stay", try await names("/New").filter { $0.hasPrefix("same") }.count == 20 && left().isEmpty)
}

/// A move to another place copies first. What is removed afterwards is only what was copied.
func moveTrial() async throws {
  /// Everything in an item as a move would copy it, which leaves out what is hidden.
  func copied(_ path: String) async throws -> [String: Copied] {
    var all: [String: Copied] = [:]
    let item = try await folder.list((path as NSString).deletingLastPathComponent).first { $0["path"] as? String == path }!
    all[path] = Copied(folder: item["folder"] as! Bool, size: item["size"] as! Int, modifiedAt: item["modifiedAt"] as! Double)
    guard item["folder"] as? Bool == true else { return all }
    for child in try await folder.list(path) { all.merge(try await copied(child["path"] as! String)) { one, _ in one } }
    return all
  }
  try write("Move/plain/a.txt", "a")
  try write("Move/plain/in/b.txt", "b")
  try write("Move/plain/.DS_Store", "x")
  check("removes a folder that was copied whole", try await folder.remove("/Move/plain", copied: copied("/Move/plain"), landed: nil) == 0 && text("Move/plain/a.txt") == nil)

  try write("Move/project/a.txt", "a")
  try write("Move/project/.env", "secret")
  try write("Move/project/.git/HEAD", "main")
  try files.createSymbolicLink(at: root.appendingPathComponent("Move/project/link"), withDestinationURL: ground)
  let seen = try await folder.list("/Move/project", hidden: true)
  check("names hidden items and links when asked", seen.filter { $0["hidden"] as? Bool == true }.compactMap { $0["name"] as? String }.sorted() == [".env", ".git", "link"])
  check("and says which is a folder", seen.first { $0["name"] as? String == ".git" }?["folder"] as? Bool == true && seen.first { $0["name"] as? String == "link" }?["folder"] as? Bool == false)
  check("keeps a folder with hidden items and links", try await folder.remove("/Move/project", copied: copied("/Move/project"), landed: nil) == 3 && text("Move/project/.env") == "secret" && text("Move/project/a.txt") == "a")

  try write("Move/busy/a.txt", "a")
  let before = try await copied("/Move/busy")
  try write("Move/busy/new.txt", "came later")
  check("keeps a folder that got something new", try await folder.remove("/Move/busy", copied: before, landed: nil) == 1 && text("Move/busy/a.txt") == "a" && text("Move/busy/new.txt") == "came later")
  let both = try await copied("/Move/busy")
  try write("Move/busy/a.txt", "changed since")
  check("keeps a folder in which something changed", try await folder.remove("/Move/busy", copied: both, landed: nil) == 1 && text("Move/busy/a.txt") == "changed since")
  let one = try await copied("/Move/busy/new.txt")
  try write("Move/busy/new.txt", "and changed")
  check("keeps a file that changed", try await folder.remove("/Move/busy/new.txt", copied: one, landed: nil) == 1 && text("Move/busy/new.txt") == "and changed")
  check("an item that is gone already is done", try await folder.remove("/Move/nowhere", copied: [:], landed: nil) == 0)

  // Another added folder can lie inside this one, or be reached by another path.
  try write("Move/Trip/day.txt", "day")
  let inner = OpenFolder(root: root.appendingPathComponent("Move/Trip"))
  check("knows a folder that lies in the item", try folder.lies("/Move/Trip", inner, "/") == "inside" && folder.lies("/Move", inner, "/") == "inside")
  check("knows the folder the item is in", try folder.lies("/Move/Trip/day.txt", inner, "/") == "beside")
  check("and one that is somewhere else", try folder.lies("/Move/busy", inner, "/") == "")
  try files.createSymbolicLink(at: ground.appendingPathComponent("detour"), withDestinationURL: root.appendingPathComponent("Move/Trip"))
  check("also by another path", try folder.lies("/Move/Trip", OpenFolder(root: ground.appendingPathComponent("detour")), "/") == "inside")
  try write("Move/Trip/Trip/day.txt", "day")
  let whole = try await copied("/Move/Trip")
  let copy = root.appendingPathComponent("Move/Trip/Trip")
  check("never removes a folder with its own copy in it", await problem { try await folder.remove("/Move/Trip", copied: whole, landed: copy) } == .itself && text("Move/Trip/Trip/day.txt") == "day")
  let file = try await copied("/Move/Trip/day.txt")
  check("never removes a file that is its own copy", await problem { try await folder.remove("/Move/Trip/day.txt", copied: file, landed: inner.find("/day.txt")) } == .itself && text("Move/Trip/day.txt") == "day")
  check("keeps the original when its copy is gone", await problem { try await folder.remove("/Move/Trip", copied: whole, landed: root.appendingPathComponent("no such copy")) } == .uncopied && text("Move/Trip/day.txt") == "day")
  check("a folder never moves into itself", await problem { try await folder.move("/Move/Trip", into: "/Move/Trip/Trip") } == .itself)

  try write("Move/notes", "n")
  check("changes only the capitals of a name", try await folder.rename("/Move/notes", to: "Notes")["name"] as? String == "Notes")
  check("and leaves one file", try await names("/Move").filter { $0.lowercased().hasPrefix("notes") } == ["Notes"])
}

/// On another drive the contents can't be shared, so this really copies, with steps and a stop in the middle.
func slowTrial(_ drive: URL) async throws {
  let there = OpenFolder(root: drive)
  let big = ground.appendingPathComponent("big.bin")
  try Data(count: 60_000_000).write(to: big)
  var parts: [Double] = []
  _ = try await there.add(big, name: "big.bin", into: "/", Job { parts.append($0) })
  check("a slow copy tells how far it is", parts.count > 5 && parts == parts.sorted() && parts.last! > 0.9)
  var job: Job!
  job = Job { if $0 > 0.3 { job.stop() } }
  check("a slow copy can be stopped", await problem { try await there.add(big, name: "half.bin", into: "/", job) } == .stopped)
  check("and leaves nothing", try files.contentsOfDirectory(atPath: drive.path).filter { !$0.hasPrefix(".") || $0.hasPrefix(".misty-") } == ["big.bin"])
  check("numbers names there too", try await there.add(changedFile(), name: "big.bin", into: "/", Job())["name"] as? String == "big 2.bin")
  let second = try await there.list("/").first { $0["name"] as? String == "big 2.bin" }!
  let old = Old(path: "/big 2.bin", size: second["size"] as! Int, modifiedAt: second["modifiedAt"] as! Double)
  check("replaces there too", try await there.add(big, over: old, Job())["size"] as? Int == 60_000_000)
  check("a full drive says so", await problem {
    for _ in 0..<9 { _ = try await there.add(big, name: "more.bin", into: "/", Job()) }
    return 0
  } == .full)
  check("and leaves no half", try files.contentsOfDirectory(atPath: drive.path).filter { $0.hasPrefix(".misty-") }.isEmpty)
}
func changedFile() -> URL { ground.appendingPathComponent("changed.txt") }

func keptTrial() async throws {
  let name = "misty-folders-test-\(UUID().uuidString)"
  let settings = UserDefaults(suiteName: name)!
  defer { settings.removePersistentDomain(forName: name) }
  let documents = ground.appendingPathComponent("Documents")
  let theirs = ground.appendingPathComponent("Theirs")
  for folder in [documents, theirs] { try files.createDirectory(at: folder, withIntermediateDirectories: true) }
  let kept = KeptFolders(settings: settings, documents: documents)
  func entries(_ id: String) async throws -> Int { try await kept.open(id) { try await $0.list("/").count } }

  check("makes Misty's own folder", try await entries(KeptFolders.misty) == 0 && files.fileExists(atPath: documents.appendingPathComponent("Misty").path))
  check("refuses its own data", await problem { try kept.keep(documents) } == .own)
  check("refuses a folder around its own data", await problem { try kept.keep(ground) } == .own)
  try kept.keep(theirs)
  let id = kept.all()[0]["id"]!
  check("keeps a folder", try await entries(id) == 0 && kept.all()[0]["name"] == "Theirs")
  try kept.keep(theirs)
  check("keeps it once", kept.all().count == 1 && kept.all()[0]["id"] == id)
  let renamed = ground.appendingPathComponent("Renamed")
  try files.moveItem(at: theirs, to: renamed)
  check("follows a renamed folder", try await entries(id) == 0)
  try files.removeItem(at: renamed)
  check("says when it is gone", await problem { try await entries(id) } == .folder)
  check("and keeps its row", kept.all().count == 1)
  kept.forget(id)
  check("forgets", kept.all().isEmpty)
}

do {
  try await trial()
  try await keptTrial()
  if CommandLine.arguments.count > 1 { try await slowTrial(URL(fileURLWithPath: CommandLine.arguments[1])) }
} catch {
  print("BROKEN  stopped early: \(error)")
  broken += 1
}
try? files.removeItem(at: ground)
print(broken == 0 ? "all good" : "\(broken) broken")
exit(broken == 0 ? 0 : 1)
