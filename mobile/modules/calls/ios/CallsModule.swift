import AVFoundation
import ExpoModulesCore
import ReplayKit

/// Asks iOS to share the whole screen. A small part of Misty that runs on its own records it (plugins/screen_broadcast)
/// and says so through these names, since the two share nothing else but a folder.
public class CallsModule: Module {
  private var players: [URL: AVAudioPlayer] = [:]
  private var picker: RPSystemBroadcastPickerView?
  private var started: String { "\(Bundle.main.bundleIdentifier ?? "").broadcast.started" }
  private var stopped: String { "\(Bundle.main.bundleIdentifier ?? "").broadcast.stopped" }

  public func definition() -> ModuleDefinition {
    Name("MistyCalls")
    Events("small", "sharing")

    Function("began") { (_: String) in }
    Function("ended") {}
    /// Plays a short sound along with the call, wherever the call is heard.
    AsyncFunction("play") { (file: URL) in
      let player = try self.players[file] ?? AVAudioPlayer(contentsOf: file)
      self.players[file] = player
      player.currentTime = 0
      player.play()
    }.runOnQueue(.main)

    AsyncFunction("setPicture") { (_: Bool) in }

    /// Opens iOS's own sheet, where the person starts it. False if this build can't record the screen.
    AsyncFunction("askToShare") { () -> Bool in
      guard
        let app = Bundle.main.bundleIdentifier,
        let group = Bundle.main.object(forInfoDictionaryKey: "RTCAppGroupIdentifier") as? String,
        FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: group) != nil,
        let window = UIApplication.shared.connectedScenes.compactMap({ ($0 as? UIWindowScene)?.keyWindow }).first
      else { return false }
      let picker = self.picker ?? RPSystemBroadcastPickerView(frame: CGRect(x: -60, y: -60, width: 50, height: 50))
      picker.preferredExtension = "\(app).broadcast"
      picker.showsMicrophoneButton = false
      picker.accessibilityElementsHidden = true
      window.addSubview(picker)
      self.picker = picker
      guard let button = picker.subviews.compactMap({ $0 as? UIButton }).first else { return false }
      button.sendActions(for: .touchUpInside)
      return true
    }.runOnQueue(.main)

    OnCreate {
      self.listen(self.started)
      self.listen(self.stopped)
    }

    OnDestroy {
      CFNotificationCenterRemoveEveryObserver(CFNotificationCenterGetDarwinNotifyCenter(), Unmanaged.passUnretained(self).toOpaque())
      DispatchQueue.main.async { [picker = self.picker] in picker?.removeFromSuperview() }
    }
  }

  private func listen(_ name: String) {
    CFNotificationCenterAddObserver(
      CFNotificationCenterGetDarwinNotifyCenter(),
      Unmanaged.passUnretained(self).toOpaque(),
      { _, observer, name, _, _ in
        guard let observer, let name else { return }
        let module = Unmanaged<CallsModule>.fromOpaque(observer).takeUnretainedValue()
        module.sendEvent("sharing", ["on": (name.rawValue as String).hasSuffix(".started")])
      },
      name as CFString, nil, .deliverImmediately)
  }
}
