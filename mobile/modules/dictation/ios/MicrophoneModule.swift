import AVFoundation
import ExpoModulesCore

/// Records a few seconds and plays them back, so a person can hear how their microphone sounds. The sound never leaves the phone.
public class MicrophoneModule: Module {
  private lazy var test = MicrophoneTest(
    level: { [weak self] in self?.sendEvent("level", ["level": $0]) },
    recorded: { [weak self] in self?.sendEvent("recorded", ["problem": $0 as Any]) },
    played: { [weak self] in self?.sendEvent("played", [:]) })

  public func definition() -> ModuleDefinition {
    Name("MistyMicrophone")
    Events("level", "recorded", "played")

    AsyncFunction("record") { (promise: Promise) in
      askForMicrophone { allowed in
        DispatchQueue.main.async {
          guard allowed else { return promise.reject(NoMicrophone("Misty can't use the microphone. Allow it in this phone's settings, then try again.")) }
          do {
            try self.test.record()
            promise.resolve()
          } catch {
            self.test.discard()
            promise.reject(NoMicrophone("The microphone couldn't be started. Another app may be using it."))
          }
        }
      }
    }
    AsyncFunction("play") {
      do { try self.test.play() } catch { throw NoMicrophone("Couldn't play the recording.") }
    }.runOnQueue(.main)
    Function("finish") { DispatchQueue.main.async { self.test.finish() } }
    Function("pause") { DispatchQueue.main.async { self.test.pause() } }
    Function("discard") { DispatchQueue.main.async { self.test.discard() } }
    OnDestroy { DispatchQueue.main.async { self.test.discard() } }
  }
}

/// One recording. Only used on the main thread.
private final class MicrophoneTest: NSObject, AVAudioRecorderDelegate, AVAudioPlayerDelegate {
  private let file = FileManager.default.temporaryDirectory.appendingPathComponent("microphone-test.m4a")
  private let level: (Double) -> Void
  private let recorded: (String?) -> Void
  private let played: () -> Void
  private var recorder: AVAudioRecorder?
  private var player: AVAudioPlayer?
  private var meter: Timer?
  private var interruption: NSObjectProtocol?

  init(level: @escaping (Double) -> Void, recorded: @escaping (String?) -> Void, played: @escaping () -> Void) {
    self.level = level
    self.recorded = recorded
    self.played = played
    super.init()
  }

  func record() throws {
    discard()
    let session = AVAudioSession.sharedInstance()
    try session.setCategory(.playAndRecord, mode: .default, options: .defaultToSpeaker)
    try session.setActive(true)
    let recorder = try AVAudioRecorder(url: file, settings: [AVFormatIDKey: Int(kAudioFormatMPEG4AAC), AVSampleRateKey: 44_100, AVNumberOfChannelsKey: 1])
    self.recorder = recorder
    recorder.delegate = self
    recorder.isMeteringEnabled = true
    guard recorder.record(forDuration: 10) else { throw NoMicrophone("") }
    meter = Timer.scheduledTimer(withTimeInterval: 0.1, repeats: true) { [weak self] _ in
      guard let recorder = self?.recorder else { return }
      recorder.updateMeters()
      // Speech is between 50 decibels under the loudest there is and that.
      self?.level(min(1, max(0, (Double(recorder.averagePower(forChannel: 0)) + 50) / 50)))
    }
    // A call or an alarm took the microphone, so what was said until then is kept.
    interruption = NotificationCenter.default.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] _ in self?.finish() }
  }

  func finish() { recorder?.stop() }

  func play() throws {
    try AVAudioSession.sharedInstance().setCategory(.playback)
    try AVAudioSession.sharedInstance().setActive(true)
    let player = try self.player ?? AVAudioPlayer(contentsOf: file)
    self.player = player
    player.delegate = self
    guard player.play() else { throw NoMicrophone("") }
  }

  func pause() {
    player?.pause()
    letGo()
  }

  func discard() {
    let used = recorder != nil || player != nil
    recorder?.delegate = nil
    recorder?.stop()
    recorder = nil
    player?.stop()
    player = nil
    stopMeter()
    if used { letGo() }
    try? FileManager.default.removeItem(at: file)
  }

  func audioRecorderDidFinishRecording(_ recorder: AVAudioRecorder, successfully flag: Bool) {
    DispatchQueue.main.async {
      guard recorder === self.recorder else { return }
      self.recorder = nil
      self.stopMeter()
      self.letGo()
      self.recorded(flag ? nil : "No sound was recorded. Try again.")
    }
  }

  func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
    DispatchQueue.main.async {
      guard player === self.player else { return }
      self.letGo()
      self.played()
    }
  }

  private func stopMeter() {
    meter?.invalidate()
    meter = nil
    if let interruption { NotificationCenter.default.removeObserver(interruption) }
    interruption = nil
  }

  /// Another app's music goes on.
  private func letGo() { try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation) }
}

private final class NoMicrophone: Exception, @unchecked Sendable {
  private let said: String
  init(_ said: String) {
    self.said = said
    super.init()
  }
  override var reason: String { said }
}
