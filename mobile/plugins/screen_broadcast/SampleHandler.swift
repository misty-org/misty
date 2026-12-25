import CoreImage
import ReplayKit

/// Records the screen for a call. iOS runs it apart from Misty, so it hands each picture over through a socket in the
/// folder the two share. It sends nothing anywhere else, keeps nothing, and leaves out all sound.
final class SampleHandler: RPBroadcastSampleHandler {
  private var sender: PictureSender?
  private var app: String { (Bundle.main.bundleIdentifier ?? "").replacingOccurrences(of: ".broadcast", with: "", options: [.backwards, .anchored]) }

  override func broadcastStarted(withSetupInfo setupInfo: [String: NSObject]?) {
    guard
      let group = Bundle.main.object(forInfoDictionaryKey: "RTCAppGroupIdentifier") as? String,
      let folder = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group)
    else { return end("This build of Misty can’t share the screen.") }
    let sender = PictureSender(path: folder.appendingPathComponent("rtc_SSFD").path) { [weak self] shared in
      self?.end(shared ? "The screen is no longer shared." : "Start sharing from a call in Misty.")
    }
    self.sender = sender
    tell("started")
    sender.connect()
  }

  override func broadcastFinished() {
    sender?.close()
    tell("stopped")
  }

  override func processSampleBuffer(_ sampleBuffer: CMSampleBuffer, with sampleBufferType: RPSampleBufferType) {
    if sampleBufferType == .video { sender?.send(sampleBuffer) }
  }

  private func end(_ reason: String) {
    tell("stopped")
    finishBroadcastWithError(NSError(domain: "Misty", code: 0, userInfo: [NSLocalizedDescriptionKey: reason]))
  }

  private func tell(_ what: String) {
    let name = CFNotificationName("\(app).broadcast.\(what)" as CFString)
    CFNotificationCenterPostNotification(CFNotificationCenterGetDarwinNotifyCenter(), name, nil, nil, true)
  }
}
